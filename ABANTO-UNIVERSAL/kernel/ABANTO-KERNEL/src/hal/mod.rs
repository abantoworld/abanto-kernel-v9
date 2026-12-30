// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)
// Environment: #![no_std], zero unsafe, zero alloc

//! Universal Hardware Abstraction Layer (HAL) trait boundary.
//!
//! Shared kernel core subsystems interact with platform hardware exclusively
//! through these architecture-neutral types and traits. Concrete hardware
//! backends live under `arch/{x86_64,aarch64,riscv64}` inside the same single
//! `abanto-kernel` crate (never separate kernel forks).

pub mod baremetal;
pub mod bus;
pub mod discovery;
pub mod dma;

use abanto_kernel_abi::{AbantoArchId, AbantoKernelError};

/// Supported physical/virtual page translation granules across all target
/// architectures and resource-constrained platforms.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PageGranule {
    /// 4 KiB page granule (x86_64, AArch64, RISC-V 64 baseline).
    K4 = 4096,
    /// 16 KiB page granule (AArch64 / modern mobile & workstation systems).
    K16 = 16_384,
    /// 64 KiB page granule (AArch64 / server & HPC systems).
    K64 = 65_536,
    /// Flat physical / MPU-protected platform with no MMU page granule.
    NoMmu = 0,
}

impl PageGranule {
    /// Returns the granule size in bytes, or `None` when [`Self::NoMmu`] is active.
    #[inline]
    pub const fn byte_size(self) -> Option<u64> {
        match self {
            Self::K4 => Some(4096),
            Self::K16 => Some(16_384),
            Self::K64 => Some(65_536),
            Self::NoMmu => None,
        }
    }

    /// Returns `true` when `addr` is aligned to this granule (always `true` for [`Self::NoMmu`]).
    #[inline]
    pub const fn is_aligned(self, addr: u64) -> bool {
        match self.byte_size() {
            Some(sz) => (addr & (sz - 1)) == 0,
            None => true,
        }
    }

    /// Returns the alignment mask (`size - 1`), or `0` for [`Self::NoMmu`].
    #[inline]
    pub const fn offset_mask(self) -> u64 {
        match self.byte_size() {
            Some(sz) => sz - 1,
            None => 0,
        }
    }
}

/// Firmware discovery mechanism reported at kernel entry.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirmwareKind {
    /// Unknown or custom bootloader handoff.
    Unknown = 0,
    /// UEFI firmware (x86_64, AArch64, RISC-V 64).
    Uefi = 1,
    /// Multiboot2 / Limine style boot handoff.
    MultibootOrLimine = 2,
    /// Flattened Device Tree (FDT / DTB) platform description.
    DeviceTree = 3,
    /// OpenSBI supervisor binary interface (RISC-V 64).
    OpenSbi = 4,
    /// ACPI tables layered over platform firmware.
    Acpi = 5,
}

/// Advisory device-category profile hint enabling one universal kernel core to
/// tune defaults without branching into separate kernels.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceProfileHint {
    /// Generic/unspecified target hardware.
    Generic = 0,
    /// Desktop, laptop, notebook, convertible, or workstation.
    PersonalComputing = 1,
    /// Server, multi-socket HPC, or virtualized enterprise host.
    ServerInfrastructure = 2,
    /// Smartphone, tablet, or ARM-based mobile computer.
    Mobile = 3,
    /// Industrial embedded board or single-board computer (SBC).
    Embedded = 4,
    /// Resource-constrained IoT or connected smart platform.
    IoT = 5,
    /// Future/experimental hardware platform class.
    FutureHardware = 6,
}

/// Static capabilities advertised by an architecture HAL backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchDescriptor {
    /// Canonical `abanto-kernel-abi` architecture identifier.
    pub arch_id: AbantoArchId,
    /// Short lowercase architecture name (e.g., `"x86_64"`).
    pub name: &'static str,
    /// Default base page granule used on this target.
    pub default_granule: PageGranule,
    /// Bitmask of supported [`PageGranule`] variants (bit 0=4K, 1=16K, 2=64K, 3=NoMmu).
    pub supported_granules_mask: u8,
    /// Syscall trap mechanism summary (e.g., `"syscall"`, `"svc #0x41"`, `"ecall"`).
    pub syscall_trap: &'static str,
    /// Primary firmware discovery interface.
    pub primary_firmware: FirmwareKind,
    /// Hardware virtual memory modes summary (e.g., `"4/5-level paging"`).
    pub paging_modes: &'static str,
    /// Interrupt controller family summary.
    pub interrupt_controller: &'static str,
    /// True when the architecture uses strict alignment traps by default.
    pub strict_alignment: bool,
    /// Maximum portable atomic width in bits enforced by the shared core contract.
    pub portable_atomic_bits: u16,
}

/// Bit flag for 4 KiB page granule support inside [`ArchDescriptor::supported_granules_mask`].
pub const GRANULE_FLAG_4K: u8 = 1 << 0;
/// Bit flag for 16 KiB page granule support inside [`ArchDescriptor::supported_granules_mask`].
pub const GRANULE_FLAG_16K: u8 = 1 << 1;
/// Bit flag for 64 KiB page granule support inside [`ArchDescriptor::supported_granules_mask`].
pub const GRANULE_FLAG_64K: u8 = 1 << 2;
/// Bit flag for flat/MPU no-MMU operation inside [`ArchDescriptor::supported_granules_mask`].
pub const GRANULE_FLAG_NOMMU: u8 = 1 << 3;

impl ArchDescriptor {
    /// Returns `true` when `granule` is supported by this architecture descriptor.
    #[inline]
    pub const fn supports_granule(self, granule: PageGranule) -> bool {
        let bit = match granule {
            PageGranule::K4 => GRANULE_FLAG_4K,
            PageGranule::K16 => GRANULE_FLAG_16K,
            PageGranule::K64 => GRANULE_FLAG_64K,
            PageGranule::NoMmu => GRANULE_FLAG_NOMMU,
        };
        (self.supported_granules_mask & bit) != 0
    }
}

/// Low-level CPU control contract implemented by each architecture backend.
pub trait CpuHal {
    /// Returns the hardware architecture identifier.
    fn arch_id(&self) -> AbantoArchId;

    /// Returns the logical identifier of the executing CPU core.
    fn current_cpu_id(&self) -> u32;

    /// Hints the CPU to enter a brief low-power idle state until the next event.
    fn wait_for_interrupt(&self);

    /// Halts the executing CPU core permanently (e.g., on unrecoverable panic).
    fn halt_forever(&self) -> !;
}

/// Low-level virtual/MPU memory contract implemented by each architecture backend.
pub trait MemoryHal {
    /// Returns the active translation granule.
    fn active_granule(&self) -> PageGranule;

    /// Invalidates any cached address translation for `virt_addr`.
    fn flush_tlb_page(&mut self, virt_addr: u64);

    /// Invalidates all cached address translations for the active address space.
    fn flush_tlb_all(&mut self);
}

/// Low-level interrupt controller contract (`xAPIC/x2APIC`, `GIC`, `PLIC/AIA`).
pub trait InterruptHal {
    /// Globally enables maskable interrupts for the calling core.
    fn enable_local(&mut self);

    /// Globally disables maskable interrupts for the calling core.
    fn disable_local(&mut self);

    /// Acknowledges completion of hardware interrupt vector `irq`.
    fn end_of_interrupt(&mut self, irq: u32) -> Result<(), AbantoKernelError>;
}

/// Low-level monotonic clock and tick timer contract.
pub trait TimerHal {
    /// Returns elapsed monotonic nanoseconds since platform timer initialization.
    fn monotonic_ns(&self) -> u64;

    /// Programs a one-shot timer event `delta_ns` nanoseconds from now.
    fn arm_oneshot_ns(&mut self, delta_ns: u64) -> Result<(), AbantoKernelError>;
}

/// Low-level early diagnostic console contract (UART/serial/recovery output).
pub trait ConsoleHal {
    /// Writes a bounded UTF-8/ASCII byte slice to the early console and returns
    /// the number of bytes emitted.
    fn write_bytes(&mut self, data: &[u8]) -> Result<usize, AbantoKernelError>;
}

/// Low-level platform power and thermal transition contract.
pub trait PowerThermalHal {
    /// Requests a graceful platform reboot via firmware/PSCI/SBI/reset vector.
    fn reboot(&mut self) -> Result<(), AbantoKernelError>;

    /// Requests a graceful platform power-off.
    fn power_off(&mut self) -> Result<(), AbantoKernelError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_granule_alignment_rules() {
        assert_eq!(PageGranule::K4.byte_size(), Some(4096));
        assert_eq!(PageGranule::K16.byte_size(), Some(16_384));
        assert_eq!(PageGranule::K64.byte_size(), Some(65_536));
        assert_eq!(PageGranule::NoMmu.byte_size(), None);

        assert!(PageGranule::K4.is_aligned(0x2000));
        assert!(!PageGranule::K4.is_aligned(0x2001));
        assert!(PageGranule::K16.is_aligned(0x4000));
        assert!(!PageGranule::K16.is_aligned(0x2000));
        assert!(PageGranule::K64.is_aligned(0x1_0000));
        assert!(!PageGranule::K64.is_aligned(0x4000));
        assert!(PageGranule::NoMmu.is_aligned(0x123));
    }
}
