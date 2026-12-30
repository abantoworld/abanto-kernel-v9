// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 2 Kernel Core — Unified Runtime & Syscall Dispatch)
// Environment: #![no_std], zero unsafe, zero alloc

//! Architecture-neutral kernel runtime state and syscall dispatcher.
//!
//! All three mandatory CPU backends (`x86_64`, `AArch64`, `RISC-V 64`) decode
//! hardware trap registers into [`AbantoSyscallFrame`] and invoke
//! [`KernelRuntime::dispatch_syscall`] — keeping one single kernel core with
//! zero duplicated policy logic.

use abanto_ipc_protocol::{AbantoCapToken, AbantoDoorbellId, AbantoEndpointId};
use abanto_kernel_abi::{
    AbantoCapRights, AbantoKernelError, AbantoSyscallFrame, AbantoSyscallId, ABANTO_KERNEL_ABI_MAJOR,
    ABANTO_KERNEL_ABI_MINOR,
};

use crate::hal::{ArchDescriptor, DeviceProfileHint, PowerThermalHal, TimerHal};
use crate::kernel_core::diag::DiagRing;
use crate::kernel_core::domain::{DomainId, DomainKind, DomainTable};
use crate::kernel_core::grants::{FastpathDoorbellTable, PageGrantTable};
use crate::kernel_core::ipc::IpcRouter;
use crate::kernel_core::scheduler::{Scheduler, ThreadPriority};
use crate::kernel_core::security::check_rights_attenuation;

/// Unified Ring-0 runtime state container (strictly zero heap).
#[derive(Clone, Copy, Debug)]
pub struct KernelRuntime {
    /// Active target architecture descriptor.
    pub arch: ArchDescriptor,
    /// Advisory device category profile.
    pub device_profile: DeviceProfileHint,
    /// Protection domains and exclusive display/input leases.
    pub domains: DomainTable,
    /// Deterministic priority round-robin thread scheduler.
    pub scheduler: Scheduler,
    /// Capability-checked bounded IPC endpoint router.
    pub ipc: IpcRouter,
    /// Capability-checked zero-copy `FLAG_BORROWED` page-grant registry.
    pub grants: PageGrantTable,
    /// Fastpath doorbell registry signaling lock-free SPSC rings with zero copy.
    pub doorbells: FastpathDoorbellTable,
    /// Bounded early diagnostic log ring.
    pub diag: DiagRing,
    /// True when firmware provided a linear framebuffer.
    pub has_framebuffer: bool,
    /// Linear framebuffer physical address (0 if headless).
    pub framebuffer_phys: u64,
    /// Linear framebuffer packed dimensions `(width << 32) | height`.
    pub framebuffer_dims: u64,
}

impl KernelRuntime {
    /// Constructs a fresh runtime instance bound to `arch` and `device_profile`.
    pub const fn new(
        arch: ArchDescriptor,
        device_profile: DeviceProfileHint,
        framebuffer_phys: u64,
        framebuffer_dims: u64,
    ) -> Self {
        Self {
            arch,
            device_profile,
            domains: DomainTable::new(),
            scheduler: Scheduler::new(),
            ipc: IpcRouter::new(),
            grants: PageGrantTable::new(arch.default_granule),
            doorbells: FastpathDoorbellTable::new(),
            diag: DiagRing::new(),
            has_framebuffer: framebuffer_phys != 0 && framebuffer_dims != 0,
            framebuffer_phys,
            framebuffer_dims,
        }
    }

    /// Parses a raw syscall identifier into [`AbantoSyscallId`].
    pub const fn parse_syscall_id(raw: u64) -> Option<AbantoSyscallId> {
        match raw {
            0x0001 => Some(AbantoSyscallId::ThreadYield),
            0x0002 => Some(AbantoSyscallId::ThreadExit),
            0x0003 => Some(AbantoSyscallId::ThreadCreate),
            0x0004 => Some(AbantoSyscallId::DomainCreate),
            0x0005 => Some(AbantoSyscallId::DomainDestroy),
            0x0006 => Some(AbantoSyscallId::DomainFaultBind),
            0x0101 => Some(AbantoSyscallId::IpcEndpointCreate),
            0x0102 => Some(AbantoSyscallId::IpcSend),
            0x0103 => Some(AbantoSyscallId::IpcReceive),
            0x0104 => Some(AbantoSyscallId::IpcCall),
            0x0105 => Some(AbantoSyscallId::DoorbellRegister),
            0x0106 => Some(AbantoSyscallId::DoorbellRing),
            0x0201 => Some(AbantoSyscallId::MemMapAnon),
            0x0202 => Some(AbantoSyscallId::MemUnmap),
            0x0203 => Some(AbantoSyscallId::MemGrantCreate),
            0x0204 => Some(AbantoSyscallId::MemProtect),
            0x0205 => Some(AbantoSyscallId::SharedWindowMap),
            0x0206 => Some(AbantoSyscallId::SharedWindowUnmap),
            0x0207 => Some(AbantoSyscallId::MmioMap),
            0x0208 => Some(AbantoSyscallId::DmaWindowCreate),
            0x0209 => Some(AbantoSyscallId::DmaWindowSync),
            0x020A => Some(AbantoSyscallId::MemGrantReturn),
            0x0301 => Some(AbantoSyscallId::CapAttenuate),
            0x0302 => Some(AbantoSyscallId::CapRevoke),
            0x0303 => Some(AbantoSyscallId::CapInspect),
            0x0401 => Some(AbantoSyscallId::ClockMonotonicNs),
            0x0402 => Some(AbantoSyscallId::IrqBind),
            0x0403 => Some(AbantoSyscallId::IrqWait),
            0x0404 => Some(AbantoSyscallId::IrqAck),
            0x0501 => Some(AbantoSyscallId::DiagWrite),
            0x0502 => Some(AbantoSyscallId::KernelInfo),
            0x0601 => Some(AbantoSyscallId::DisplayQuery),
            0x0602 => Some(AbantoSyscallId::DisplayMap),
            0x0603 => Some(AbantoSyscallId::DisplayLeaseRelease),
            0x0604 => Some(AbantoSyscallId::PowerTransition),
            _ => None,
        }
    }

    /// Dispatches an architecture-neutral [`AbantoSyscallFrame`] on behalf of `caller`.
    pub fn dispatch_syscall(
        &mut self,
        caller: DomainId,
        frame: &mut AbantoSyscallFrame,
        timer: &impl TimerHal,
        power: &mut impl PowerThermalHal,
    ) {
        let Some(syscall) = Self::parse_syscall_id(frame.id) else {
            frame.ret = AbantoKernelError::InvalidSyscall as i64;
            frame.ret_aux = 0;
            return;
        };

        let result = self.dispatch_syscall_inner(caller, frame, timer, power, syscall);
        match result {
            Ok((ret, aux)) => {
                frame.ret = ret;
                frame.ret_aux = aux;
            }
            Err(err) => Self::fail(frame, err),
        }
    }

    fn dispatch_syscall_inner(
        &mut self,
        caller: DomainId,
        frame: &AbantoSyscallFrame,
        timer: &impl TimerHal,
        power: &mut impl PowerThermalHal,
        syscall: AbantoSyscallId,
    ) -> Result<(i64, u64), AbantoKernelError> {
        match syscall {
            AbantoSyscallId::ThreadYield => {
                let next = self.scheduler.yield_current();
                Ok((AbantoKernelError::Ok as i64, next.0 as u64))
            }
            AbantoSyscallId::ThreadExit => {
                let next = self.scheduler.exit_current(frame.args[0] as i64)?;
                Ok((AbantoKernelError::Ok as i64, next.0 as u64))
            }
            AbantoSyscallId::ThreadCreate => {
                let prio = match frame.args[0] {
                    1 => ThreadPriority::Background,
                    2 => ThreadPriority::Normal,
                    3 => ThreadPriority::Interactive,
                    4 => ThreadPriority::RealTime,
                    _ => return Err(AbantoKernelError::InvalidArgument),
                };
                let tid = self
                    .scheduler
                    .spawn_thread(caller, prio, frame.args[1], frame.args[2])?;
                Ok((AbantoKernelError::Ok as i64, tid.0 as u64))
            }
            AbantoSyscallId::DomainCreate => {
                let kind = match frame.args[0] {
                    1 => DomainKind::OsCore,
                    2 => DomainKind::GuiEngine,
                    3 => DomainKind::Driver,
                    4 => DomainKind::Application,
                    _ => return Err(AbantoKernelError::InvalidArgument),
                };
                let id = self
                    .domains
                    .create_domain(caller, kind, AbantoCapRights(frame.args[1]))?;
                Ok((AbantoKernelError::Ok as i64, id.0 as u64))
            }
            AbantoSyscallId::DomainDestroy => {
                self.domains
                    .destroy_domain(caller, DomainId(frame.args[0] as u32))?;
                Ok((AbantoKernelError::Ok as i64, 0))
            }
            AbantoSyscallId::DomainFaultBind => {
                self.domains.bind_fault_endpoint(
                    caller,
                    DomainId(frame.args[0] as u32),
                    AbantoEndpointId(frame.args[1]),
                )?;
                Ok((AbantoKernelError::Ok as i64, 0))
            }
            AbantoSyscallId::IpcEndpointCreate => match self.ipc.create_endpoint(caller) {
                Ok(ep) => Ok((AbantoKernelError::Ok as i64, ep.0)),
                Err(_) => Err(AbantoKernelError::Busy),
            },
            AbantoSyscallId::DoorbellRegister => {
                let db = self
                    .doorbells
                    .register_doorbell(caller, AbantoEndpointId(frame.args[0]))?;
                Ok((AbantoKernelError::Ok as i64, db.0))
            }
            AbantoSyscallId::DoorbellRing => {
                let kicks = self
                    .doorbells
                    .ring_doorbell(AbantoDoorbellId(frame.args[0]))?;
                Ok((AbantoKernelError::Ok as i64, kicks))
            }
            AbantoSyscallId::MemGrantCreate => {
                // Zero-copy FLAG_BORROWED page grant: args = [borrower_domain, phys_base, byte_len, rw_flags]
                let entry = self.grants.grant_borrowed_pages(
                    caller,
                    DomainId(frame.args[0] as u32),
                    frame.args[1],
                    frame.args[2],
                    frame.args[3] as u32,
                )?;
                Ok((AbantoKernelError::Ok as i64, entry.grant_cap.0))
            }
            AbantoSyscallId::MemGrantReturn => {
                let lender = self
                    .grants
                    .return_borrowed_pages(caller, AbantoCapToken(frame.args[0]))?;
                Ok((AbantoKernelError::Ok as i64, lender.0 as u64))
            }
            AbantoSyscallId::CapAttenuate => {
                let desc = self.domains.get(caller).ok_or(AbantoKernelError::NotFound)?;
                let child = check_rights_attenuation(desc.rights, AbantoCapRights(frame.args[0]))
                    .map_err(|_| AbantoKernelError::CapabilityDenied)?;
                Ok((AbantoKernelError::Ok as i64, child.0))
            }
            AbantoSyscallId::CapInspect => {
                let desc = self.domains.get(caller).ok_or(AbantoKernelError::NotFound)?;
                Ok((AbantoKernelError::Ok as i64, desc.rights.0))
            }
            AbantoSyscallId::ClockMonotonicNs => Ok((AbantoKernelError::Ok as i64, timer.monotonic_ns())),
            AbantoSyscallId::KernelInfo => {
                let packed_ver = ((self.arch.arch_id as u64) << 32)
                    | ((ABANTO_KERNEL_ABI_MAJOR as u64) << 16)
                    | (ABANTO_KERNEL_ABI_MINOR as u64);
                Ok((AbantoKernelError::Ok as i64, packed_ver))
            }
            AbantoSyscallId::DisplayQuery => {
                if !self.has_framebuffer {
                    Err(AbantoKernelError::NotFound)
                } else {
                    Ok((self.framebuffer_phys as i64, self.framebuffer_dims))
                }
            }
            AbantoSyscallId::DisplayMap => {
                self.domains.acquire_display_lease(caller)?;
                if !self.has_framebuffer {
                    return Err(AbantoKernelError::NotFound);
                }
                Ok((self.framebuffer_phys as i64, self.framebuffer_dims))
            }
            AbantoSyscallId::DisplayLeaseRelease => {
                self.domains.release_display_lease(caller)?;
                Ok((AbantoKernelError::Ok as i64, 0))
            }
            AbantoSyscallId::PowerTransition => {
                let desc = self.domains.get(caller).ok_or(AbantoKernelError::NotFound)?;
                if !desc.rights.is_superset_of(AbantoCapRights::POWER_CTRL) {
                    return Err(AbantoKernelError::CapabilityDenied);
                }
                match frame.args[0] {
                    1 => {
                        power.reboot()?;
                        Ok((AbantoKernelError::Ok as i64, 0))
                    }
                    2 => {
                        power.power_off()?;
                        Ok((AbantoKernelError::Ok as i64, 0))
                    }
                    _ => Err(AbantoKernelError::InvalidArgument),
                }
            }
            AbantoSyscallId::DiagWrite => {
                // Bounded inline byte emission (up to 8 bytes packed in arg0, len in arg1).
                let len = (frame.args[1] as usize).min(8);
                let bytes = frame.args[0].to_le_bytes();
                let written = self.diag.write(&bytes[..len]);
                Ok((AbantoKernelError::Ok as i64, written as u64))
            }
            // Syscalls requiring live MMU page tables, IOMMU, or arch trap buffers
            // explicitly return UnsupportedArch until arch-specific backends link.
            AbantoSyscallId::IpcSend
            | AbantoSyscallId::IpcReceive
            | AbantoSyscallId::IpcCall
            | AbantoSyscallId::MemMapAnon
            | AbantoSyscallId::MemUnmap
            | AbantoSyscallId::MemProtect
            | AbantoSyscallId::SharedWindowMap
            | AbantoSyscallId::SharedWindowUnmap
            | AbantoSyscallId::MmioMap
            | AbantoSyscallId::DmaWindowCreate
            | AbantoSyscallId::DmaWindowSync
            | AbantoSyscallId::CapRevoke
            | AbantoSyscallId::IrqBind
            | AbantoSyscallId::IrqWait
            | AbantoSyscallId::IrqAck => Err(AbantoKernelError::UnsupportedArch),
        }
    }

    #[inline]
    fn fail(frame: &mut AbantoSyscallFrame, err: AbantoKernelError) {
        frame.ret = err as i64;
        frame.ret_aux = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arch::x86_64::X86_64_DESCRIPTOR;

    struct FakeTimer(u64);
    impl TimerHal for FakeTimer {
        fn monotonic_ns(&self) -> u64 {
            self.0
        }
        fn arm_oneshot_ns(&mut self, _delta_ns: u64) -> Result<(), AbantoKernelError> {
            Ok(())
        }
    }

    struct FakePower {
        rebooted: bool,
        off: bool,
    }
    impl PowerThermalHal for FakePower {
        fn reboot(&mut self) -> Result<(), AbantoKernelError> {
            self.rebooted = true;
            Ok(())
        }
        fn power_off(&mut self) -> Result<(), AbantoKernelError> {
            self.off = true;
            Ok(())
        }
    }

    #[test]
    fn dispatches_kernel_info_clock_domain_and_power_syscalls() {
        let mut rt = KernelRuntime::new(
            X86_64_DESCRIPTOR,
            DeviceProfileHint::PersonalComputing,
            0xE000_0000,
            (1920u64 << 32) | 1080u64,
        );
        let timer = FakeTimer(42_000);
        let mut power = FakePower {
            rebooted: false,
            off: false,
        };

        let mut info_frame = AbantoSyscallFrame {
            id: AbantoSyscallId::KernelInfo as u64,
            args: [0; 6],
            ret: -1,
            ret_aux: 0,
        };
        rt.dispatch_syscall(DomainId::KERNEL, &mut info_frame, &timer, &mut power);
        assert_eq!(info_frame.ret, AbantoKernelError::Ok as i64);
        assert_eq!(info_frame.ret_aux >> 32, X86_64_DESCRIPTOR.arch_id as u64);

        let mut clk = AbantoSyscallFrame {
            id: AbantoSyscallId::ClockMonotonicNs as u64,
            args: [0; 6],
            ret: -1,
            ret_aux: 0,
        };
        rt.dispatch_syscall(DomainId::KERNEL, &mut clk, &timer, &mut power);
        assert_eq!(clk.ret_aux, 42_000);

        let mut pwr = AbantoSyscallFrame {
            id: AbantoSyscallId::PowerTransition as u64,
            args: [1, 0, 0, 0, 0, 0],
            ret: -1,
            ret_aux: 0,
        };
        rt.dispatch_syscall(DomainId::KERNEL, &mut pwr, &timer, &mut power);
        assert!(power.rebooted);

        // Zero-copy page grant + fastpath doorbell syscalls
        let ep_id = rt.ipc.create_endpoint(DomainId(2)).expect("ep");
        let mut reg_db = AbantoSyscallFrame {
            id: AbantoSyscallId::DoorbellRegister as u64,
            args: [ep_id.0, 0, 0, 0, 0, 0],
            ret: -1,
            ret_aux: 0,
        };
        rt.dispatch_syscall(DomainId(2), &mut reg_db, &timer, &mut power);
        assert_eq!(reg_db.ret, AbantoKernelError::Ok as i64);

        let mut ring_db = AbantoSyscallFrame {
            id: AbantoSyscallId::DoorbellRing as u64,
            args: [reg_db.ret_aux, 0, 0, 0, 0, 0],
            ret: -1,
            ret_aux: 0,
        };
        rt.dispatch_syscall(DomainId(1), &mut ring_db, &timer, &mut power);
        assert_eq!(ring_db.ret, AbantoKernelError::Ok as i64);
        assert_eq!(ring_db.ret_aux, 1);

        let mut grant = AbantoSyscallFrame {
            id: AbantoSyscallId::MemGrantCreate as u64,
            args: [3, 0x0090_0000, 4096, 3, 0, 0],
            ret: -1,
            ret_aux: 0,
        };
        rt.dispatch_syscall(DomainId(4), &mut grant, &timer, &mut power);
        assert_eq!(grant.ret, AbantoKernelError::Ok as i64);
        let grant_cap = AbantoCapToken(grant.ret_aux);

        let mut ret_grant = AbantoSyscallFrame {
            id: AbantoSyscallId::MemGrantReturn as u64,
            args: [grant_cap.0, 0, 0, 0, 0, 0],
            ret: -1,
            ret_aux: 0,
        };
        rt.dispatch_syscall(DomainId(3), &mut ret_grant, &timer, &mut power);
        assert_eq!(ret_grant.ret, AbantoKernelError::Ok as i64);
        assert_eq!(ret_grant.ret_aux, 4);
    }
}
