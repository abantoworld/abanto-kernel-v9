// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · AKB8 · Ring-0 · Tier 0, 1, 2, 4)
// Environment: #![no_std], zero unsafe, zero alloc

//! Formal verification proof harnesses checked with `cargo kani` on a host toolchain.
//!
//! All harnesses are strictly gated behind `#[cfg(kani)]` so standard `rustc`,
//! bare-metal builds, and host `cargo test` compile with zero extra dependencies.

#[cfg(kani)]
mod proofs {
    use abanto_kernel_abi::{
        AbantoArtifact8Kind, AbantoEnvelope8, AbantoCapRights, ENV8_ARCH_ALL, ENV8_FLAG_ISOLATED_PIE,
    };

    use crate::hal::PageGranule;
    use crate::kernel_core::domain::DomainId;
    use crate::kernel_core::paging::{
        AddressSpaceRegistry, PageMappingSpec, PAGE_PERM_DEVICE, PAGE_PERM_EXEC, PAGE_PERM_READ,
        PAGE_PERM_USER, PAGE_PERM_WRITE,
    };
    use crate::kernel_core::security::check_rights_attenuation;
    use crate::kernel_core::vfs_dispatch::{VfsDispatch, VfsDispatchOp, VfsDispatchRequest};
    use abanto_ipc_protocol::AbantoEndpointId;

    /// Proves that W^X violations are unconditionally rejected for every possible address.
    #[kani::proof]
    fn proof_paging_wx_never_allowed() {
        let virt_addr: u64 = kani::any();
        let phys_addr: u64 = kani::any();
        let byte_len: u64 = kani::any();
        let spec = PageMappingSpec {
            virt_addr,
            phys_addr,
            byte_len,
            perms: PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_EXEC | PAGE_PERM_USER,
        };
        assert!(spec
            .validate(PageGranule::K4, AbantoArtifact8Kind::PackageAep8)
            .is_err());
    }

    /// Proves `AEP8` packages can never map device MMIO pages.
    #[kani::proof]
    fn proof_aep8_cannot_map_mmio() {
        let spec = PageMappingSpec {
            virt_addr: kani::any(),
            phys_addr: kani::any(),
            byte_len: kani::any(),
            perms: PAGE_PERM_READ | PAGE_PERM_USER | PAGE_PERM_DEVICE,
        };
        assert!(spec
            .validate(PageGranule::K4, AbantoArtifact8Kind::PackageAep8)
            .is_err());
    }

    /// Proves `ADM8` and `AEP8` domains can never share the same CR3 root table or Ring-0 root.
    #[kani::proof]
    fn proof_adm8_aep8_cr3_isolation() {
        let kroot = 0x0010_0000u64;
        let root_a: u64 = kani::any();
        let root_b: u64 = kani::any();
        let mut reg = AddressSpaceRegistry::new(kroot, PageGranule::K4);
        if reg
            .bind_isolated_root(DomainId(2), AbantoArtifact8Kind::DriverAdm8, root_a)
            .is_ok()
            && reg
                .bind_isolated_root(DomainId(3), AbantoArtifact8Kind::PackageAep8, root_b)
                .is_ok()
        {
            assert!(root_a != kroot && root_b != kroot && root_a != root_b);
            assert!(reg.is_isolated(DomainId(2), DomainId(3)));
        }
    }

    /// Proves capability attenuation can never escalate rights.
    #[kani::proof]
    fn proof_capability_attenuation_no_escalation() {
        let parent = AbantoCapRights(kani::any());
        let child_req = AbantoCapRights(kani::any());
        if let Ok(derived) = check_rights_attenuation(parent, child_req) {
            assert!(parent.is_superset_of(derived));
        }
    }

    /// Proves `AbantoEnvelope8` wire serialization round-trips losslessly.
    #[kani::proof]
    fn proof_envelope8_wire_roundtrip() {
        let payload: u64 = kani::any();
        let seal_off: u32 = kani::any();
        let seal_len: u32 = kani::any();
        let env = AbantoEnvelope8::new(
            AbantoArtifact8Kind::KernelAkb8,
            ENV8_ARCH_ALL,
            ENV8_FLAG_ISOLATED_PIE,
            1,
            payload,
            seal_off,
            seal_len,
        );
        let wire = env.to_le_bytes();
        assert_eq!(AbantoEnvelope8::from_le_bytes(wire), env);
    }

    /// Proves `VfsDispatch` rejects write operations when caller holds only `READ`.
    #[kani::proof]
    fn proof_vfs_dispatch_read_cannot_write() {
        let mut vfs = VfsDispatch::new();
        let _ = vfs.bind_storage_endpoint(AbantoEndpointId(1));
        let req = VfsDispatchRequest {
            caller: DomainId(3),
            op: VfsDispatchOp::WriteStream,
            node_id: kani::any(),
            offset: kani::any(),
            length: kani::any(),
        };
        assert!(vfs.authorize_and_route(req, AbantoCapRights::READ).is_err());
    }
}
