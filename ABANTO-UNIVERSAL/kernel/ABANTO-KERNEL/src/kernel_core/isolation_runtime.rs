// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · AKB8 · Ring-0)
// Environment: #![no_std], zero unsafe, zero alloc

//! 4-Way Binary Isolation Runtime (`abanto_bin` loader) and Mode 4 Direct Boot proof.
//!
//! Strictly pure micro/hybrid kernel boundary (zero OS, zero GUI, zero device drivers):
//! - Allocates a distinct Ring-3 [`DomainId`], a unique hardware root translation
//!   table (`CR3`/`TTBR0`/`satp`) inside [`AddressSpaceRegistry`], strict `W^X`
//!   segment mappings, attenuated capability rights, and a dedicated zero-copy
//!   [`AbantoEndpointId`] inside [`IpcRouter`] for each binary:
//!   1. `abanto-kernel.akb` (`AKB8` · Ring-0)
//!   2. `abanto-os.aos` (`AOS8` · Ring-3 Independent Core 02)
//!   3. `asutra-gui.aui` (`AUI8` · Ring-3 Independent Core 03)
//!   4. `*.adm` drivers & `*.aep` apps (`ADM8` / `AEP8` · Ring-3 isolated domains)

use abanto_ipc_protocol::{AbantoDoorbellId, AbantoEndpointId};
use abanto_kernel_abi::{
    AbantoArchId, AbantoArtifact8Kind, AbantoBootMode, AbantoCapRights, AbantoKernelError,
    Aep8SandboxManifest, ENV8_FLAG_DIRECT_KERNEL,
};

use crate::hal::PageGranule;
use crate::kernel_core::abanto_bin::{load_abanto_bin, ExecutionTier};
use crate::kernel_core::domain::{DomainId, DomainKind, DomainTable};
use crate::kernel_core::grants::{FastpathDoorbellTable, PageGrantEntry, PageGrantTable};
use crate::kernel_core::ipc::IpcRouter;
use crate::kernel_core::paging::{
    AddressSpaceRegistry, PageMappingSpec, PAGE_PERM_DEVICE, PAGE_PERM_EXEC, PAGE_PERM_READ,
    PAGE_PERM_USER, PAGE_PERM_WRITE,
};

/// Verified runtime handle describing one spawned isolated Ring-3 domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnedDomain {
    /// Assigned Ring-3 protection domain identifier.
    pub domain_id: DomainId,
    /// Canonical artifact class (`AOS8`/`AUI8`/`ADM8`/`AEP8`).
    pub kind: AbantoArtifact8Kind,
    /// Execution tier enforced by `abanto_bin`.
    pub tier: ExecutionTier,
    /// Dedicated physical root translation table (`CR3`/`TTBR0`/`satp`).
    pub root_table_phys: u64,
    /// Assigned PCID / ASID tag (never 0).
    pub asid: u16,
    /// Dedicated zero-copy IPC endpoint owned exclusively by this domain.
    pub endpoint: AbantoEndpointId,
    /// Attenuated capability rights granted to this domain.
    pub granted_rights: AbantoCapRights,
}

/// Complete Ring-0 state bundle backing the 4-way binary isolation runtime.
#[derive(Clone, Copy, Debug)]
pub struct IsolationRuntime {
    /// Target CPU ISA (`x86_64`, `AArch64`, `RISC-V 64`).
    pub active_arch: AbantoArchId,
    /// Active hardware translation granule (`4K`/`16K`/`64K`).
    pub granule: PageGranule,
    /// Capability-checked protection domain table & exclusive display/input leases.
    pub domains: DomainTable,
    /// Hardware root page-table registry enforcing unique `CR3`/`TTBR0`/`satp` per binary.
    pub address_spaces: AddressSpaceRegistry,
    /// Zero-copy bounded IPC endpoint router.
    pub ipc: IpcRouter,
    /// Capability-checked zero-copy `FLAG_BORROWED` page grant registry.
    pub grants: PageGrantTable,
    /// Fastpath doorbell registry signaling SPSC shared rings without payload copies.
    pub doorbells: FastpathDoorbellTable,
}

impl IsolationRuntime {
    /// Initializes a fresh Ring-0 isolation runtime anchored to `kernel_root_phys`.
    pub const fn new(
        active_arch: AbantoArchId,
        granule: PageGranule,
        kernel_root_phys: u64,
    ) -> Self {
        Self {
            active_arch,
            granule,
            domains: DomainTable::new(),
            address_spaces: AddressSpaceRegistry::new(kernel_root_phys, granule),
            ipc: IpcRouter::new(),
            grants: PageGrantTable::new(granule),
            doorbells: FastpathDoorbellTable::new(),
        }
    }

    /// Creates a zero-copy `FLAG_BORROWED` page grant and rings its fastpath doorbell.
    pub fn grant_borrowed_window_with_doorbell(
        &mut self,
        lender: DomainId,
        borrower: DomainId,
        phys_base: u64,
        byte_len: u64,
        rw_flags: u32,
        doorbell: AbantoDoorbellId,
    ) -> Result<(PageGrantEntry, u64), AbantoKernelError> {
        let entry = self
            .grants
            .grant_borrowed_pages(lender, borrower, phys_base, byte_len, rw_flags)?;
        let kicks = self.doorbells.ring_doorbell(doorbell)?;
        Ok((entry, kicks))
    }

    /// Loads a 32-byte `abanto_bin` Ring-3 image (`AOS8`/`AUI8`/`ADM8`/`AEP8`) into its
    /// own strictly isolated domain, unique `CR3`/`TTBR0`/`satp` root, `W^X` segments,
    /// and private zero-copy IPC endpoint.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_isolated_abanto_bin(
        &mut self,
        parent: DomainId,
        image: &[u8],
        root_table_phys: u64,
        code_vaddr: u64,
        code_phys: u64,
        data_vaddr: u64,
        data_phys: u64,
        requested_rights: AbantoCapRights,
        optional_mmio: Option<PageMappingSpec>,
    ) -> Result<SpawnedDomain, AbantoKernelError> {
        let loaded = load_abanto_bin(image, self.active_arch)?;
        if !loaded.requires_cr3_isolation {
            // Ring-0 AKB8 kernels must never be spawned as Ring-3 isolated domains.
            return Err(AbantoKernelError::InvalidArgument);
        }

        let domain_kind = match loaded.kind {
            AbantoArtifact8Kind::OsAos8 => DomainKind::OsCore,
            AbantoArtifact8Kind::GuiAui8 => DomainKind::GuiEngine,
            AbantoArtifact8Kind::DriverAdm8 => DomainKind::Driver,
            AbantoArtifact8Kind::PackageAep8 => DomainKind::Application,
            AbantoArtifact8Kind::KernelAkb8 => return Err(AbantoKernelError::InvalidArgument),
        };

        // Strict W^X segment validation (R+X code, R+W data, optional MMIO only for ADM8).
        let granule_sz = self.granule.byte_size().ok_or(AbantoKernelError::UnsupportedArch)?;
        let code_spec = PageMappingSpec {
            virt_addr: code_vaddr,
            phys_addr: code_phys,
            byte_len: granule_sz,
            perms: PAGE_PERM_READ | PAGE_PERM_EXEC | PAGE_PERM_USER,
        };
        let data_spec = PageMappingSpec {
            virt_addr: data_vaddr,
            phys_addr: data_phys,
            byte_len: granule_sz,
            perms: PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_USER,
        };
        code_spec.validate(self.granule, loaded.kind)?;
        data_spec.validate(self.granule, loaded.kind)?;
        if let Some(mmio) = optional_mmio {
            if (mmio.perms & PAGE_PERM_DEVICE) == 0 {
                return Err(AbantoKernelError::InvalidArgument);
            }
            mmio.validate(self.granule, loaded.kind)?;
        }

        let domain_id = self
            .domains
            .create_domain(parent, domain_kind, requested_rights)?;
        let asid = match self
            .address_spaces
            .bind_isolated_root(domain_id, loaded.kind, root_table_phys)
        {
            Ok(a) => a,
            Err(e) => {
                let _ = self.domains.destroy_domain(DomainId::KERNEL, domain_id);
                return Err(e);
            }
        };
        let endpoint = match self.ipc.create_endpoint(domain_id) {
            Ok(ep) => ep,
            Err(_) => {
                let _ = self.address_spaces.release_domain(domain_id);
                let _ = self.domains.destroy_domain(DomainId::KERNEL, domain_id);
                return Err(AbantoKernelError::OutOfMemory);
            }
        };

        Ok(SpawnedDomain {
            domain_id,
            kind: loaded.kind,
            tier: loaded.tier,
            root_table_phys,
            asid,
            endpoint,
            granted_rights: requested_rights,
        })
    }

    /// Loads and sandboxes an `AEP8` application strictly enforcing [`Aep8SandboxManifest`]
    /// (`Apps != OS`, zero MMIO/DMA/IRQ/DISPLAY/POWER rights).
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_sandboxed_aep8(
        &mut self,
        parent: DomainId,
        image: &[u8],
        manifest: &Aep8SandboxManifest,
        root_table_phys: u64,
        code_vaddr: u64,
        code_phys: u64,
        data_vaddr: u64,
        data_phys: u64,
    ) -> Result<SpawnedDomain, AbantoKernelError> {
        manifest.validate()?;
        let rights = AbantoCapRights(manifest.requested_caps);
        let spawned = self.spawn_isolated_abanto_bin(
            parent,
            image,
            root_table_phys,
            code_vaddr,
            code_phys,
            data_vaddr,
            data_phys,
            rights,
            None,
        )?;
        if !matches!(spawned.kind, AbantoArtifact8Kind::PackageAep8) {
            let _ = self.address_spaces.release_domain(spawned.domain_id);
            let _ = self.ipc.close_endpoint(DomainId::KERNEL, spawned.endpoint);
            let _ = self.domains.destroy_domain(DomainId::KERNEL, spawned.domain_id);
            return Err(AbantoKernelError::InvalidArgument);
        }
        Ok(spawned)
    }

    /// Proves **Mode 4 (`DirectGuiMode`)**: boots `abanto-gpu.adm` (`ADM8`),
    /// `abanto-input.adm` (`ADM8`), `asutra-gui.aui` (`AUI8`), and a sandboxed
    /// `.aep` (`AEP8`) app directly over Ring-0 ABI/IPC — **zero `abanto-os.aos`**.
    #[allow(clippy::too_many_arguments)]
    pub fn boot_mode4_direct_gui_runtime(
        &mut self,
        gpu_adm8_image: &[u8],
        input_adm8_image: &[u8],
        gui_aui8_image: &[u8],
        app_aep8_image: &[u8],
        app_manifest: &Aep8SandboxManifest,
        gpu_mmio_phys: u64,
        input_mmio_phys: u64,
    ) -> Result<Mode4DirectRuntime, AbantoKernelError> {
        let granule_sz = self.granule.byte_size().ok_or(AbantoKernelError::UnsupportedArch)?;
        let gpu_rights = AbantoCapRights(
            AbantoCapRights::READ.0
                | AbantoCapRights::WRITE.0
                | AbantoCapRights::MMIO_MAP.0
                | AbantoCapRights::DMA_MAP.0
                | AbantoCapRights::IRQ_BIND.0,
        );
        let input_rights = AbantoCapRights(
            AbantoCapRights::READ.0
                | AbantoCapRights::MMIO_MAP.0
                | AbantoCapRights::IRQ_BIND.0,
        );
        let gui_rights = AbantoCapRights(
            AbantoCapRights::READ.0
                | AbantoCapRights::WRITE.0
                | AbantoCapRights::EXECUTE.0
                | AbantoCapRights::IPC_SEND.0
                | AbantoCapRights::IPC_RECV.0
                | AbantoCapRights::DISPLAY_OWN.0
                | AbantoCapRights::INPUT_OWN.0,
        );

        let gpu_mmio = PageMappingSpec {
            virt_addr: 0x1000_0000,
            phys_addr: gpu_mmio_phys,
            byte_len: granule_sz,
            perms: PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_USER | PAGE_PERM_DEVICE,
        };
        let input_mmio = PageMappingSpec {
            virt_addr: 0x1001_0000,
            phys_addr: input_mmio_phys,
            byte_len: granule_sz,
            perms: PAGE_PERM_READ | PAGE_PERM_USER | PAGE_PERM_DEVICE,
        };

        let gpu_domain = self.spawn_isolated_abanto_bin(
            DomainId::KERNEL,
            gpu_adm8_image,
            0x0020_0000,
            0x0040_0000,
            0x0050_0000,
            0x0041_0000,
            0x0051_0000,
            gpu_rights,
            Some(gpu_mmio),
        )?;
        let input_domain = self.spawn_isolated_abanto_bin(
            DomainId::KERNEL,
            input_adm8_image,
            0x0030_0000,
            0x0040_0000,
            0x0060_0000,
            0x0041_0000,
            0x0061_0000,
            input_rights,
            Some(input_mmio),
        )?;
        let gui_domain = self.spawn_isolated_abanto_bin(
            DomainId::KERNEL,
            gui_aui8_image,
            0x0040_0000,
            0x0080_0000,
            0x0090_0000,
            0x0081_0000,
            0x0091_0000,
            gui_rights,
            None,
        )?;
        // Mode 4 requires AUI8 to advertise Direct Kernel support.
        let gui_loaded = load_abanto_bin(gui_aui8_image, self.active_arch)?;
        if (gui_loaded.envelope.flags & ENV8_FLAG_DIRECT_KERNEL) == 0 {
            return Err(AbantoKernelError::CapabilityDenied);
        }

        self.domains.acquire_display_lease(gui_domain.domain_id)?;
        self.domains.acquire_input_lease(gui_domain.domain_id)?;

        let app_domain = self.spawn_sandboxed_aep8(
            DomainId::KERNEL,
            app_aep8_image,
            app_manifest,
            0x0050_0000,
            0x00C0_0000,
            0x00D0_0000,
            0x00C1_0000,
            0x00D1_0000,
        )?;

        Ok(Mode4DirectRuntime {
            boot_mode: AbantoBootMode::DirectGuiMode,
            has_os_aos8: false,
            gpu_driver: gpu_domain,
            input_driver: input_domain,
            gui_engine: gui_domain,
            live_aep8_app: app_domain,
        })
    }
}

/// Verified handle set produced by [`IsolationRuntime::boot_mode4_direct_gui_runtime`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode4DirectRuntime {
    /// Confirmed `AbantoBootMode::DirectGuiMode` (Mode 4).
    pub boot_mode: AbantoBootMode,
    /// Always `false` in Mode 4 (`abanto-os.aos` never loaded).
    pub has_os_aos8: bool,
    /// Isolated Ring-3 `abanto-gpu.adm` domain.
    pub gpu_driver: SpawnedDomain,
    /// Isolated Ring-3 `abanto-input.adm` domain.
    pub input_driver: SpawnedDomain,
    /// Isolated Ring-3 `asutra-gui.aui` domain owning display & input leases.
    pub gui_engine: SpawnedDomain,
    /// Sandboxed Ring-3 `.aep` (`AEP8`) application domain.
    pub live_aep8_app: SpawnedDomain,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel_core::ipc::empty_envelope;
    use abanto_ipc_protocol::{ABANTO_SHMEM_FLAG_READ, ABANTO_SHMEM_FLAG_WRITE};
    use abanto_kernel_abi::{
        AbantoEnvelope8, AEP8_FLAG_DIRECT_GUI_OK, AEP8_FLAG_EPHEMERAL, ENV8_ARCH_ALL,
        ENV8_FLAG_HEADLESS_OK, ENV8_FLAG_ISOLATED_PIE,
    };

    fn make_image(kind: AbantoArtifact8Kind, flags: u16) -> [u8; 32 + 128 + 64] {
        let mut buf = [0u8; 32 + 128 + 64];
        let env = AbantoEnvelope8::new(kind, ENV8_ARCH_ALL, flags, 1, 128, 160, 64);
        buf[..32].copy_from_slice(&env.to_le_bytes());
        buf
    }

    #[test]
    fn proves_four_way_isolation_and_mode4_direct_gui_plus_aep8_without_os() {
        let mut rt = IsolationRuntime::new(AbantoArchId::X86_64, PageGranule::K4, 0x0010_0000);
        let gpu_img = make_image(AbantoArtifact8Kind::DriverAdm8, ENV8_FLAG_ISOLATED_PIE);
        let input_img = make_image(AbantoArtifact8Kind::DriverAdm8, ENV8_FLAG_ISOLATED_PIE);
        let gui_img = make_image(
            AbantoArtifact8Kind::GuiAui8,
            ENV8_FLAG_DIRECT_KERNEL | ENV8_FLAG_ISOLATED_PIE,
        );
        let app_img = make_image(
            AbantoArtifact8Kind::PackageAep8,
            ENV8_FLAG_HEADLESS_OK | ENV8_FLAG_ISOLATED_PIE,
        );
        let app_manifest = Aep8SandboxManifest::new(
            7,
            AEP8_FLAG_DIRECT_GUI_OK | AEP8_FLAG_EPHEMERAL,
            0,
            AbantoCapRights::READ.0
                | AbantoCapRights::WRITE.0
                | AbantoCapRights::EXECUTE.0
                | AbantoCapRights::IPC_SEND.0
                | AbantoCapRights::IPC_RECV.0,
            32,
            1,
        );

        let m4 = rt
            .boot_mode4_direct_gui_runtime(
                &gpu_img,
                &input_img,
                &gui_img,
                &app_img,
                &app_manifest,
                0xFE00_0000,
                0xFE01_0000,
            )
            .expect("mode 4 boot ok");

        assert!(!m4.has_os_aos8);
        assert_eq!(rt.domains.display_owner(), Some(m4.gui_engine.domain_id));
        assert_eq!(rt.domains.input_owner(), Some(m4.gui_engine.domain_id));
        // Every spawned binary owns a distinct CR3 root.
        assert!(rt.address_spaces.is_isolated(m4.gpu_driver.domain_id, m4.input_driver.domain_id));
        assert!(rt.address_spaces.is_isolated(m4.gpu_driver.domain_id, m4.gui_engine.domain_id));
        assert!(rt.address_spaces.is_isolated(m4.gui_engine.domain_id, m4.live_aep8_app.domain_id));
        assert!(rt.address_spaces.is_isolated(m4.input_driver.domain_id, m4.live_aep8_app.domain_id));

        // Live zero-copy IPC frame from AEP8 app -> ASUTRA-GUI without ABANTO-OS.
        let mut msg = empty_envelope();
        msg.header.sender = m4.live_aep8_app.endpoint;
        msg.header.receiver = m4.gui_engine.endpoint;
        msg.header.payload_len = 4;
        msg.payload[..4].copy_from_slice(b"AEP8");
        assert_eq!(rt.ipc.send(msg), Ok(()));
        let recv = rt
            .ipc
            .receive(m4.gui_engine.domain_id, m4.gui_engine.endpoint)
            .expect("ipc ok")
            .expect("msg");
        assert_eq!(&recv.payload[..4], b"AEP8");

        // Zero-copy FLAG_BORROWED page grant + Fastpath Doorbell from AEP8 -> ASUTRA-GUI.
        let gui_bell = rt
            .doorbells
            .register_doorbell(m4.gui_engine.domain_id, m4.gui_engine.endpoint)
            .expect("gui doorbell");
        let (grant, kicks) = rt
            .grant_borrowed_window_with_doorbell(
                m4.live_aep8_app.domain_id,
                m4.gui_engine.domain_id,
                0x00E0_0000,
                8192,
                ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE,
                gui_bell,
            )
            .expect("zero-copy borrowed grant");
        assert!(grant.lender_unmapped);
        assert!(grant.window.is_borrowed());
        assert_eq!(kicks, 1);
    }

    #[test]
    fn spawns_four_way_including_independent_os_domain_with_distinct_cr3_roots() {
        let mut rt = IsolationRuntime::new(AbantoArchId::AArch64, PageGranule::K4, 0x4000_0000);
        let os_img = make_image(
            AbantoArtifact8Kind::OsAos8,
            ENV8_FLAG_HEADLESS_OK | ENV8_FLAG_ISOLATED_PIE,
        );
        let os_dom = rt
            .spawn_isolated_abanto_bin(
                DomainId::KERNEL,
                &os_img,
                0x4020_0000,
                0x0040_0000,
                0x4050_0000,
                0x0041_0000,
                0x4051_0000,
                AbantoCapRights(AbantoCapRights::READ.0 | AbantoCapRights::IPC_SEND.0),
                None,
            )
            .expect("os domain spawned");
        assert_eq!(os_dom.tier, ExecutionTier::Ring3Os);
        // Reusing the OS root table for another domain must fail.
        let gui_img = make_image(
            AbantoArtifact8Kind::GuiAui8,
            ENV8_FLAG_DIRECT_KERNEL | ENV8_FLAG_ISOLATED_PIE,
        );
        assert_eq!(
            rt.spawn_isolated_abanto_bin(
                DomainId::KERNEL,
                &gui_img,
                0x4020_0000,
                0x0080_0000,
                0x4060_0000,
                0x0081_0000,
                0x4061_0000,
                AbantoCapRights::DISPLAY_OWN,
                None,
            ),
            Err(AbantoKernelError::CapabilityDenied)
        );
    }
}
