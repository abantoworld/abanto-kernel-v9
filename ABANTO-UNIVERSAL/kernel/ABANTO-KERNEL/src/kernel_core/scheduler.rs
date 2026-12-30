// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 2 Kernel Core — Scheduler)
// Environment: #![no_std], zero unsafe, zero alloc

//! Deterministic, zero-heap, priority-aware round-robin thread scheduler.
//!
//! Architecture-neutral core: hardware context-switch trampolines live strictly
//! inside `arch/{x86_64,aarch64,riscv64}` while thread state, readiness, quantum
//! accounting, and priority selection live once in this unified core.

use abanto_kernel_abi::AbantoKernelError;

use crate::kernel_core::domain::DomainId;

/// Maximum concurrent threads tracked in the static Ring-0 scheduler table.
pub const MAX_THREADS: usize = 64;

/// Default execution quantum in scheduler ticks.
pub const DEFAULT_QUANTUM_TICKS: u32 = 10;

/// Opaque identifier of a scheduled thread slot.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThreadId(pub u32);

impl ThreadId {
    /// Idle kernel thread reserved in slot 0.
    pub const IDLE: Self = Self(0);
}

/// Static scheduling priority class (higher value is selected first).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ThreadPriority {
    /// Lowest-priority idle fallback thread.
    Idle = 0,
    /// Background maintenance or batch work.
    Background = 1,
    /// Normal application / OS service threads.
    Normal = 2,
    /// Interactive UI/compositor or audio pipeline threads.
    Interactive = 3,
    /// Real-time / isolated IRQ driver handler threads.
    RealTime = 4,
}

/// Lifecycle state of a scheduler thread control block.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadState {
    /// Slot is free for reuse.
    Unused = 0,
    /// Eligible to run on the next dispatch.
    Ready = 1,
    /// Currently executing on a CPU core.
    Running = 2,
    /// Waiting on a kernel IPC receive or event notification.
    BlockedIpc = 3,
    /// Terminated cleanly and awaiting slot reclamation.
    Exited = 4,
}

/// Fixed-size thread control block stored in Ring-0 static memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadControlBlock {
    /// Thread identifier.
    pub id: ThreadId,
    /// Owning protection domain.
    pub domain: DomainId,
    /// Scheduling priority class.
    pub priority: ThreadPriority,
    /// Lifecycle state.
    pub state: ThreadState,
    /// Initial instruction pointer / entry address.
    pub entry_ip: u64,
    /// Initial stack pointer.
    pub stack_ptr: u64,
    /// Remaining ticks in the current execution quantum.
    pub remaining_quantum: u32,
    /// Exit status code reported on `ThreadExit`.
    pub exit_code: i64,
    /// Monotonic total scheduler ticks consumed by this thread.
    pub total_ticks: u64,
}

impl ThreadControlBlock {
    const fn empty() -> Self {
        Self {
            id: ThreadId(0),
            domain: DomainId::KERNEL,
            priority: ThreadPriority::Idle,
            state: ThreadState::Unused,
            entry_ip: 0,
            stack_ptr: 0,
            remaining_quantum: 0,
            exit_code: 0,
            total_ticks: 0,
        }
    }
}

/// Static, zero-heap, multi-architecture thread scheduler.
#[derive(Clone, Copy, Debug)]
pub struct Scheduler {
    threads: [ThreadControlBlock; MAX_THREADS],
    current: ThreadId,
    rr_cursors: [usize; 5],
    total_switches: u64,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl Scheduler {
    /// Initializes a fresh scheduler with `ThreadId::IDLE` running in slot 0.
    pub const fn new() -> Self {
        let mut threads = [ThreadControlBlock::empty(); MAX_THREADS];
        threads[0] = ThreadControlBlock {
            id: ThreadId::IDLE,
            domain: DomainId::KERNEL,
            priority: ThreadPriority::Idle,
            state: ThreadState::Running,
            entry_ip: 0,
            stack_ptr: 0,
            remaining_quantum: DEFAULT_QUANTUM_TICKS,
            exit_code: 0,
            total_ticks: 0,
        };
        Self {
            threads,
            current: ThreadId::IDLE,
            rr_cursors: [1; 5],
            total_switches: 0,
        }
    }

    /// Returns the currently running thread identifier.
    #[inline]
    pub const fn current_thread(&self) -> ThreadId {
        self.current
    }

    /// Returns the total context-switch count performed since boot.
    #[inline]
    pub const fn total_switches(&self) -> u64 {
        self.total_switches
    }

    /// Returns a copy of the control block for `id` if allocated.
    pub fn get(&self, id: ThreadId) -> Option<ThreadControlBlock> {
        let idx = id.0 as usize;
        if idx >= MAX_THREADS {
            return None;
        }
        let t = self.threads[idx];
        if t.state == ThreadState::Unused {
            None
        } else {
            Some(t)
        }
    }

    /// Spawns a new runnable thread inside `domain`.
    pub fn spawn_thread(
        &mut self,
        domain: DomainId,
        priority: ThreadPriority,
        entry_ip: u64,
        stack_ptr: u64,
    ) -> Result<ThreadId, AbantoKernelError> {
        if priority == ThreadPriority::Idle {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let mut slot = None;
        let mut i = 1usize;
        while i < MAX_THREADS {
            if matches!(
                self.threads[i].state,
                ThreadState::Unused | ThreadState::Exited
            ) {
                slot = Some(i);
                break;
            }
            i += 1;
        }
        let idx = slot.ok_or(AbantoKernelError::OutOfMemory)?;
        let id = ThreadId(idx as u32);
        self.threads[idx] = ThreadControlBlock {
            id,
            domain,
            priority,
            state: ThreadState::Ready,
            entry_ip,
            stack_ptr,
            remaining_quantum: DEFAULT_QUANTUM_TICKS,
            exit_code: 0,
            total_ticks: 0,
        };
        Ok(id)
    }

    /// Advances the current thread by one timer tick and preempts if its quantum expires.
    ///
    /// Returns the newly running [`ThreadId`] after scheduling.
    pub fn on_timer_tick(&mut self) -> ThreadId {
        let cur_idx = self.current.0 as usize;
        self.threads[cur_idx].total_ticks = self.threads[cur_idx].total_ticks.saturating_add(1);
        if self.threads[cur_idx].remaining_quantum > 1 {
            self.threads[cur_idx].remaining_quantum -= 1;
            return self.current;
        }
        self.threads[cur_idx].remaining_quantum = 0;
        self.schedule_next()
    }

    /// Voluntarily yields the current thread's remaining quantum.
    pub fn yield_current(&mut self) -> ThreadId {
        let cur_idx = self.current.0 as usize;
        if self.threads[cur_idx].state == ThreadState::Running {
            self.threads[cur_idx].remaining_quantum = 0;
        }
        self.schedule_next()
    }

    /// Blocks the current non-idle thread on IPC and switches to the next ready thread.
    pub fn block_current_on_ipc(&mut self) -> Result<ThreadId, AbantoKernelError> {
        let cur_idx = self.current.0 as usize;
        if cur_idx == 0 {
            return Err(AbantoKernelError::InvalidState);
        }
        self.threads[cur_idx].state = ThreadState::BlockedIpc;
        Ok(self.schedule_next())
    }

    /// Wakes a thread currently blocked on IPC back to [`ThreadState::Ready`].
    pub fn wake_thread(&mut self, id: ThreadId) -> Result<(), AbantoKernelError> {
        let idx = id.0 as usize;
        if idx == 0 || idx >= MAX_THREADS {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.threads[idx].state != ThreadState::BlockedIpc {
            return Err(AbantoKernelError::InvalidState);
        }
        self.threads[idx].state = ThreadState::Ready;
        self.threads[idx].remaining_quantum = DEFAULT_QUANTUM_TICKS;
        Ok(())
    }

    /// Terminates the current non-idle thread with `exit_code` and reschedules.
    pub fn exit_current(&mut self, exit_code: i64) -> Result<ThreadId, AbantoKernelError> {
        let cur_idx = self.current.0 as usize;
        if cur_idx == 0 {
            return Err(AbantoKernelError::InvalidState);
        }
        self.threads[cur_idx].state = ThreadState::Exited;
        self.threads[cur_idx].exit_code = exit_code;
        self.threads[cur_idx].remaining_quantum = 0;
        Ok(self.schedule_next())
    }

    /// Selects the highest-priority ready thread using round-robin tie breaking.
    pub fn schedule_next(&mut self) -> ThreadId {
        let cur_idx = self.current.0 as usize;
        if self.threads[cur_idx].state == ThreadState::Running {
            self.threads[cur_idx].state = ThreadState::Ready;
        }

        let mut best_prio = ThreadPriority::Idle;
        let mut found = false;

        let mut scan_idx = 1usize;
        while scan_idx < MAX_THREADS {
            if self.threads[scan_idx].state == ThreadState::Ready {
                let prio = self.threads[scan_idx].priority;
                if !found || prio > best_prio {
                    best_prio = prio;
                    found = true;
                }
            }
            scan_idx += 1;
        }

        let mut best_idx = 0usize;
        if found {
            let prio_idx = best_prio as usize;
            let cursor = self.rr_cursors[prio_idx];
            let mut offset = 0usize;
            while offset < MAX_THREADS {
                let idx = (cursor + offset) % MAX_THREADS;
                if idx != 0
                    && self.threads[idx].state == ThreadState::Ready
                    && self.threads[idx].priority == best_prio
                {
                    best_idx = idx;
                    break;
                }
                offset += 1;
            }
            let mut next_cursor = (best_idx + 1) % MAX_THREADS;
            if next_cursor == 0 {
                next_cursor = 1;
            }
            self.rr_cursors[prio_idx] = next_cursor;
        }

        self.threads[best_idx].state = ThreadState::Running;
        self.threads[best_idx].remaining_quantum = DEFAULT_QUANTUM_TICKS;

        let next = ThreadId(best_idx as u32);
        if next != self.current {
            self.total_switches = self.total_switches.saturating_add(1);
            self.current = next;
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prioritizes_realtime_and_round_robins_equal_priority() {
        let mut sched = Scheduler::new();
        let normal_a = sched
            .spawn_thread(DomainId(1), ThreadPriority::Normal, 0x1000, 0x8000)
            .expect("normal a");
        let normal_b = sched
            .spawn_thread(DomainId(1), ThreadPriority::Normal, 0x2000, 0x9000)
            .expect("normal b");
        let rt_irq = sched
            .spawn_thread(DomainId(2), ThreadPriority::RealTime, 0x3000, 0xA000)
            .expect("rt irq");

        assert_eq!(sched.yield_current(), rt_irq);
        assert_eq!(sched.block_current_on_ipc(), Ok(normal_a));
        assert_eq!(sched.yield_current(), normal_b);
        assert_eq!(sched.yield_current(), normal_a);

        // Waking real-time thread preempts on next schedule decision.
        assert_eq!(sched.wake_thread(rt_irq), Ok(()));
        assert_eq!(sched.yield_current(), rt_irq);
        assert_eq!(sched.exit_current(0), Ok(normal_b));
        assert_eq!(
            sched.get(rt_irq).expect("rt exited").state,
            ThreadState::Exited
        );
    }
}
