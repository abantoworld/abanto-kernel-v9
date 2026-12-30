// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · AKB8 · Ring-0)
// Environment: #![no_std], zero unsafe, zero alloc

//! Freestanding Ring-0 kernel entry bridge (`abanto_kernel_rust_entry`) and
//! strict 3-binary launch validation across Boot Modes 1–4.
//!
//! Guarantees:
//! - Matches the exact two-register ABI forwarded by `arch/{x86_64,aarch64,riscv64}/entry.S`.
//! - Enforces strict separation between `abanto-kernel.akb` (`AKB8`),
//!   `abanto-os.aos` (`AOS8`), and `asutra-gui.aui` (`AUI8`).
//! - Proves Mode 4 (`DirectGuiMode`): `asutra-gui.aui` launches directly over
//!   kernel ABI/IPC with **zero** `abanto-os.aos` artifact present.

use abanto_kernel_abi::{
    AbantoArtifact8Kind, AbantoBootMode, AbantoEnvelope8, AbantoKernelError,
    ENV8_FLAG_DIRECT_KERNEL, ENV8_FLAG_HEADLESS_OK, ENV8_FLAG_OS_ADAPTER,
};

/// Validated 3-binary execution plan returned before spawning Ring-3 domains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreeBinaryLaunchPlan {
    /// Selected boot mode (`MinimalKernel`, `CliMode`, `HeadlessMode`, `RecoveryMode`, `GuiMode`, `DirectGuiMode`).
    pub boot_mode: AbantoBootMode,
    /// Ring-0 kernel artifact present (`abanto-kernel.akb`, always `true`).
    pub kernel_akb8: bool,
    /// Independent Ring-3 OS artifact spawned (`abanto-os.aos`).
    pub spawn_os_aos8: bool,
    /// Independent Ring-3 GPU-native UI engine spawned (`asutra-gui.aui`).
    pub spawn_gui_aui8: bool,
    /// True only for Mode 4 (`DirectGuiMode`) — `asutra-gui.aui` talks directly to Ring-0 ABI/IPC.
    pub direct_kernel_gui: bool,
}

/// Verifies strict 3-binary isolation rules for `boot_mode` using 32-byte canonical envelopes.
///
/// - `MinimalKernel`: `AKB8` only (`AOS8` and `AUI8` forbidden).
/// - `CliMode` / `HeadlessMode` / `RecoveryMode`: `AKB8` + `AOS8` (`AUI8` forbidden; `HEADLESS_OK` required).
/// - `GuiMode` (Mode 3): `AKB8` + `AOS8` + `AUI8` (`OS_ADAPTER` required on `AUI8`).
/// - `DirectGuiMode` (Mode 4): `AKB8` + `AUI8` (`AOS8` **strictly forbidden**; `DIRECT_KERNEL` required on `AUI8`).
pub const fn verify_three_binary_launch(
    boot_mode: AbantoBootMode,
    akb8_env: &AbantoEnvelope8,
    akb8_bytes: u64,
    aos8_opt: Option<(&AbantoEnvelope8, u64)>,
    aui8_opt: Option<(&AbantoEnvelope8, u64)>,
) -> Result<ThreeBinaryLaunchPlan, AbantoKernelError> {
    let k_kind = match akb8_env.validate(akb8_bytes) {
        Ok(k) => k,
        Err(e) => return Err(e),
    };
    if !matches!(k_kind, AbantoArtifact8Kind::KernelAkb8) {
        return Err(AbantoKernelError::InvalidArgument);
    }

    match boot_mode {
        AbantoBootMode::MinimalKernel => {
            if aos8_opt.is_some() || aui8_opt.is_some() {
                return Err(AbantoKernelError::CapabilityDenied);
            }
            Ok(ThreeBinaryLaunchPlan {
                boot_mode,
                kernel_akb8: true,
                spawn_os_aos8: false,
                spawn_gui_aui8: false,
                direct_kernel_gui: false,
            })
        }
        AbantoBootMode::CliMode | AbantoBootMode::HeadlessMode | AbantoBootMode::RecoveryMode => {
            if aui8_opt.is_some() {
                return Err(AbantoKernelError::CapabilityDenied);
            }
            let Some((aos_env, aos_bytes)) = aos8_opt else {
                return Err(AbantoKernelError::NotFound);
            };
            let o_kind = match aos_env.validate(aos_bytes) {
                Ok(k) => k,
                Err(e) => return Err(e),
            };
            if !matches!(o_kind, AbantoArtifact8Kind::OsAos8) {
                return Err(AbantoKernelError::InvalidArgument);
            }
            if (aos_env.flags & ENV8_FLAG_HEADLESS_OK) == 0 {
                return Err(AbantoKernelError::InvalidState);
            }
            Ok(ThreeBinaryLaunchPlan {
                boot_mode,
                kernel_akb8: true,
                spawn_os_aos8: true,
                spawn_gui_aui8: false,
                direct_kernel_gui: false,
            })
        }
        AbantoBootMode::GuiMode => {
            let Some((aos_env, aos_bytes)) = aos8_opt else {
                return Err(AbantoKernelError::NotFound);
            };
            let Some((aui_env, aui_bytes)) = aui8_opt else {
                return Err(AbantoKernelError::NotFound);
            };
            let o_kind = match aos_env.validate(aos_bytes) {
                Ok(k) => k,
                Err(e) => return Err(e),
            };
            let g_kind = match aui_env.validate(aui_bytes) {
                Ok(k) => k,
                Err(e) => return Err(e),
            };
            if !matches!(o_kind, AbantoArtifact8Kind::OsAos8)
                || !matches!(g_kind, AbantoArtifact8Kind::GuiAui8)
            {
                return Err(AbantoKernelError::InvalidArgument);
            }
            if (aui_env.flags & ENV8_FLAG_OS_ADAPTER) == 0 {
                return Err(AbantoKernelError::CapabilityDenied);
            }
            Ok(ThreeBinaryLaunchPlan {
                boot_mode,
                kernel_akb8: true,
                spawn_os_aos8: true,
                spawn_gui_aui8: true,
                direct_kernel_gui: false,
            })
        }
        AbantoBootMode::DirectGuiMode => {
            // Strict Mode 4 guarantee: abanto-os.aos MUST NOT be loaded.
            if aos8_opt.is_some() {
                return Err(AbantoKernelError::CapabilityDenied);
            }
            let Some((aui_env, aui_bytes)) = aui8_opt else {
                return Err(AbantoKernelError::NotFound);
            };
            let g_kind = match aui_env.validate(aui_bytes) {
                Ok(k) => k,
                Err(e) => return Err(e),
            };
            if !matches!(g_kind, AbantoArtifact8Kind::GuiAui8) {
                return Err(AbantoKernelError::InvalidArgument);
            }
            if (aui_env.flags & ENV8_FLAG_DIRECT_KERNEL) == 0 {
                return Err(AbantoKernelError::CapabilityDenied);
            }
            Ok(ThreeBinaryLaunchPlan {
                boot_mode,
                kernel_akb8: true,
                spawn_os_aos8: false,
                spawn_gui_aui8: true,
                direct_kernel_gui: true,
            })
        }
    }
}

/// Freestanding Ring-0 entry symbol invoked directly by `arch/{x86_64,aarch64,riscv64}/entry.S`.
///
/// ABI convention:
/// - `x86_64`: `primary_arg` = `AbantoBootDescriptor`/`ABBT` physical pointer, `secondary_arg` = `0`
/// - `aarch64`: `primary_arg` = `AbantoBootDescriptor`/`ABBT` physical pointer, `secondary_arg` = `0`
/// - `riscv64`: `primary_arg` = boot hart ID, `secondary_arg` = `AbantoBootDescriptor`/FDT physical pointer
#[cfg(target_os = "none")]
#[no_mangle]
pub extern "C" fn abanto_kernel_rust_entry(primary_arg: u64, secondary_arg: u64) -> ! {
    // Keep both handoff registers visibly consumed without referencing OS/GUI state.
    let _handoff_tag = primary_arg ^ secondary_arg;
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_kernel_abi::{ABANTO_KERNEL_ABI_MINOR, ENV8_ARCH_ALL, ENV8_FLAG_ISOLATED_PIE};

    fn make_env(kind: AbantoArtifact8Kind, flags: u16) -> AbantoEnvelope8 {
        AbantoEnvelope8::new(kind, ENV8_ARCH_ALL, flags, ABANTO_KERNEL_ABI_MINOR, 4096, 4128, 64)
    }

    #[test]
    fn enforces_strict_three_binary_separation_and_mode4_os_free_boot() {
        let akb = make_env(AbantoArtifact8Kind::KernelAkb8, ENV8_FLAG_HEADLESS_OK);
        let aos = make_env(
            AbantoArtifact8Kind::OsAos8,
            ENV8_FLAG_HEADLESS_OK | ENV8_FLAG_ISOLATED_PIE,
        );
        let aui_m3 = make_env(
            AbantoArtifact8Kind::GuiAui8,
            ENV8_FLAG_OS_ADAPTER | ENV8_FLAG_ISOLATED_PIE,
        );
        let aui_m4 = make_env(
            AbantoArtifact8Kind::GuiAui8,
            ENV8_FLAG_DIRECT_KERNEL | ENV8_FLAG_ISOLATED_PIE,
        );
        let total = 32 + 4096 + 64;

        // Mode 1/2: headless OS only, GUI denied.
        let cli = verify_three_binary_launch(
            AbantoBootMode::CliMode,
            &akb,
            total,
            Some((&aos, total)),
            None,
        )
        .expect("cli ok");
        assert!(cli.spawn_os_aos8 && !cli.spawn_gui_aui8);
        assert_eq!(
            verify_three_binary_launch(
                AbantoBootMode::HeadlessMode,
                &akb,
                total,
                Some((&aos, total)),
                Some((&aui_m3, total)),
            ),
            Err(AbantoKernelError::CapabilityDenied)
        );

        // Mode 3: AKB8 + AOS8 + AUI8 (OS adapter).
        let m3 = verify_three_binary_launch(
            AbantoBootMode::GuiMode,
            &akb,
            total,
            Some((&aos, total)),
            Some((&aui_m3, total)),
        )
        .expect("mode 3 ok");
        assert!(m3.spawn_os_aos8 && m3.spawn_gui_aui8 && !m3.direct_kernel_gui);

        // Mode 4: AKB8 + AUI8 direct kernel — AOS8 strictly forbidden.
        let m4 = verify_three_binary_launch(
            AbantoBootMode::DirectGuiMode,
            &akb,
            total,
            None,
            Some((&aui_m4, total)),
        )
        .expect("mode 4 ok");
        assert!(!m4.spawn_os_aos8 && m4.spawn_gui_aui8 && m4.direct_kernel_gui);
        assert_eq!(
            verify_three_binary_launch(
                AbantoBootMode::DirectGuiMode,
                &akb,
                total,
                Some((&aos, total)),
                Some((&aui_m4, total)),
            ),
            Err(AbantoKernelError::CapabilityDenied)
        );
        assert_eq!(
            verify_three_binary_launch(
                AbantoBootMode::DirectGuiMode,
                &akb,
                total,
                None,
                Some((&aui_m3, total)),
            ),
            Err(AbantoKernelError::CapabilityDenied)
        );
    }
}
