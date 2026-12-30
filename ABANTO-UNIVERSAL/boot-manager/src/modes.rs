// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-boot-manager (Hardware Bootstrap Layer)
// Environment: #![no_std], zero unsafe, zero alloc

//! Boot personality definitions and profile verification for the four
//! `boot-manager/` modes (`cli-mode`, `gui-mode`, `headless-mode`, `recovery-mode`)
//! plus minimal kernel bring-up and OS-free Direct GUI (Mode 4).

use abanto_kernel_abi::{AbantoBootMode, AbantoKernelError};

/// Declarative launch requirements for one `boot-manager` personality.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootModeProfile {
    /// Target boot mode passed inside [`abanto_kernel_abi::AbantoBootDescriptor`].
    pub mode: AbantoBootMode,
    /// Stable profile directory name under `boot-manager/`.
    pub profile_id: &'static str,
    /// Requires `abanto-os.aos` (`AOS8`) Ring-3 service domain.
    pub loads_os_aos8: bool,
    /// Requires `asutra-gui.aui` (`AUI8`) Ring-3 compositor domain.
    pub loads_gui_aui8: bool,
    /// Requires firmware linear framebuffer (`GOP`/FDT scanout) before handoff.
    pub requires_framebuffer: bool,
    /// Enables recovery serial diagnostics console by default.
    pub enable_early_diag: bool,
}

/// Minimal kernel-only bring-up (`abanto-kernel.akb` only).
pub const PROFILE_MINIMAL_KERNEL: BootModeProfile = BootModeProfile {
    mode: AbantoBootMode::MinimalKernel,
    profile_id: "minimal-kernel",
    loads_os_aos8: false,
    loads_gui_aui8: false,
    requires_framebuffer: false,
    enable_early_diag: true,
};

/// Mode 1: Headless CLI (`abanto-kernel.akb` + `abanto-os.aos`, zero GUI).
pub const PROFILE_CLI_MODE: BootModeProfile = BootModeProfile {
    mode: AbantoBootMode::CliMode,
    profile_id: "cli-mode",
    loads_os_aos8: true,
    loads_gui_aui8: false,
    requires_framebuffer: false,
    enable_early_diag: true,
};

/// Mode 2: Headless server/embedded (`abanto-kernel.akb` + `abanto-os.aos`, zero GUI).
pub const PROFILE_HEADLESS_MODE: BootModeProfile = BootModeProfile {
    mode: AbantoBootMode::HeadlessMode,
    profile_id: "headless-mode",
    loads_os_aos8: true,
    loads_gui_aui8: false,
    requires_framebuffer: false,
    enable_early_diag: true,
};

/// Recovery mode (`abanto-kernel.akb` + minimal `abanto-os.aos` diagnostics, zero GUI).
pub const PROFILE_RECOVERY_MODE: BootModeProfile = BootModeProfile {
    mode: AbantoBootMode::RecoveryMode,
    profile_id: "recovery-mode",
    loads_os_aos8: true,
    loads_gui_aui8: false,
    requires_framebuffer: false,
    enable_early_diag: true,
};

/// Mode 3: Full visual desktop (`abanto-kernel.akb` + `abanto-os.aos` + `asutra-gui.aui`).
pub const PROFILE_GUI_MODE: BootModeProfile = BootModeProfile {
    mode: AbantoBootMode::GuiMode,
    profile_id: "gui-mode",
    loads_os_aos8: true,
    loads_gui_aui8: true,
    requires_framebuffer: true,
    enable_early_diag: true,
};

/// Mode 4: OS-free Direct GUI (`abanto-kernel.akb` + `asutra-gui.aui`, ZERO `abanto-os.aos`).
pub const PROFILE_DIRECT_GUI_MODE: BootModeProfile = BootModeProfile {
    mode: AbantoBootMode::DirectGuiMode,
    profile_id: "gui-mode",
    loads_os_aos8: false,
    loads_gui_aui8: true,
    requires_framebuffer: true,
    enable_early_diag: true,
};

/// Returns the canonical [`BootModeProfile`] for `mode`.
#[inline]
pub const fn profile_for_mode(mode: AbantoBootMode) -> BootModeProfile {
    match mode {
        AbantoBootMode::MinimalKernel => PROFILE_MINIMAL_KERNEL,
        AbantoBootMode::CliMode => PROFILE_CLI_MODE,
        AbantoBootMode::HeadlessMode => PROFILE_HEADLESS_MODE,
        AbantoBootMode::RecoveryMode => PROFILE_RECOVERY_MODE,
        AbantoBootMode::GuiMode => PROFILE_GUI_MODE,
        AbantoBootMode::DirectGuiMode => PROFILE_DIRECT_GUI_MODE,
    }
}

/// Verifies that firmware framebuffer availability satisfies the selected boot profile.
pub const fn check_profile_prerequisites(
    profile: BootModeProfile,
    framebuffer_phys: u64,
    framebuffer_dims: u64,
) -> Result<(), AbantoKernelError> {
    if !profile.requires_framebuffer {
        return Ok(());
    }
    let width = (framebuffer_dims >> 32) as u32;
    let height = framebuffer_dims as u32;
    if framebuffer_phys == 0 || width == 0 || height == 0 {
        return Err(AbantoKernelError::InvalidState);
    }
    Ok(())
}
