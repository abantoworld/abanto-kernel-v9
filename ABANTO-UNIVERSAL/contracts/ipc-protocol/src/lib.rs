// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AK)
// Contract: abanto-ipc-protocol v1.1.0
// Phase: Phase 1 / Canonical V9 Contract Hardening
// Status: CONTRACT AUTHORED

//! Original capability-based inter-process communication (IPC) contract for
//! ABANTO Universal Kernel v9.0.
//!
//! This crate defines wire-stable `#[repr(C)]` headers, endpoint handles,
//! capability descriptors, version negotiation, shared-memory grants, and
//! bounded error codes shared between independent system cores (`abanto-kernel.akb`,
//! `abanto-os.aos`, and `asutra-gui.aui`).

#![no_std]

use core::mem::{align_of, size_of};
use core::sync::atomic::{AtomicU64, AtomicU8, AtomicUsize, Ordering};

/// Major version of the ABANTO IPC wire protocol. Breaking changes increment this.
pub const ABANTO_IPC_VERSION_MAJOR: u16 = 1;

/// Minor version of the ABANTO IPC wire protocol. Backward-compatible additions increment this.
pub const ABANTO_IPC_VERSION_MINOR: u16 = 1;

/// Fixed magic tag identifying an ABANTO IPC v9 envelope ("ABN9").
pub const ABANTO_IPC_ENVELOPE_MAGIC: u32 = 0x4142_4E39;

/// Maximum inline payload size carried directly inside a single IPC frame (bytes).
pub const ABANTO_IPC_MAX_INLINE_BYTES: usize = 256;

/// Maximum capability tokens transferable in a single IPC envelope.
pub const ABANTO_IPC_MAX_ATTACHED_CAPS: usize = 4;

/// Special timeout value meaning "return immediately without blocking".
pub const ABANTO_IPC_TIMEOUT_POLL: u64 = 0;

/// Special timeout value meaning "block until delivered or endpoint closed".
pub const ABANTO_IPC_TIMEOUT_INFINITE: u64 = u64::MAX;

/// Shared-memory access flag permitting read mappings (`bit 0`).
pub const ABANTO_SHMEM_FLAG_READ: u32 = 1 << 0;
/// Shared-memory access flag permitting write mappings (`bit 1`).
pub const ABANTO_SHMEM_FLAG_WRITE: u32 = 1 << 1;
/// Shared-memory access flag requesting ownership transfer semantics (`bit 2`).
pub const ABANTO_SHMEM_FLAG_TRANSFER: u32 = 1 << 2;
/// Shared-memory access flag marking an exclusive zero-copy borrowed page grant (`bit 3`).
///
/// While active, the lending domain's writable mapping is revoked (`lender_unmapped`),
/// guaranteeing zero bounce-buffer copies across protection boundaries.
pub const ABANTO_SHMEM_FLAG_BORROWED: u32 = 1 << 3;
/// Canonical short alias for [`ABANTO_SHMEM_FLAG_BORROWED`].
pub const FLAG_BORROWED: u32 = ABANTO_SHMEM_FLAG_BORROWED;
/// Bitmask of all recognized v1.x shared-memory access flags.
pub const ABANTO_SHMEM_FLAGS_KNOWN_MASK: u32 = ABANTO_SHMEM_FLAG_READ
    | ABANTO_SHMEM_FLAG_WRITE
    | ABANTO_SHMEM_FLAG_TRANSFER
    | ABANTO_SHMEM_FLAG_BORROWED;

/// Magic tag identifying a zero-copy lock-free SPSC shared ring descriptor ("SPSC").
pub const ABANTO_SPSC_MAGIC: u32 = 0x5350_5343;

/// Fixed power-of-two capacity of a zero-copy lock-free console SPSC byte ring.
pub const ABANTO_CONSOLE_RING_CAPACITY: usize = 256;

/// Magic tag identifying an [`AbantoConsoleMailbox`] handshake descriptor ("ACMB").
pub const ABANTO_CONSOLE_MAILBOX_MAGIC: u32 = 0x424D_4341;

/// Opaque identifier of a registered IPC endpoint within a protection domain.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AbantoEndpointId(pub u64);

impl AbantoEndpointId {
    /// Reserved sentinel value representing no destination endpoint.
    pub const NONE: Self = Self(0);

    /// Returns `true` when the identifier refers to a non-sentinel endpoint.
    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Opaque identifier of a kernel-tracked capability slot held by a caller.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AbantoCapToken(pub u64);

impl AbantoCapToken {
    /// Sentinel value representing an empty capability slot.
    pub const EMPTY: Self = Self(0);
}

/// Communication pattern carried by an IPC envelope.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoIpcKind {
    /// One-way fire-and-forget message.
    Post = 1,
    /// Synchronous request expecting a matching correlation reply.
    Request = 2,
    /// Reply corresponding to an earlier `Request` correlation identifier.
    Reply = 3,
    /// Asynchronous event notification pushed from publisher to subscriber.
    Event = 4,
    /// Protocol version negotiation handshake prior to service traffic.
    NegotiateVersion = 5,
    /// Shared-memory window grant offering zero-copy access with explicit bounds.
    SharedMemoryGrant = 6,
}

/// Bounded queue saturation policy for an IPC endpoint.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoQueuePolicy {
    /// Reject new messages with `AbantoIpcError::QueueFull` when capacity is reached.
    RejectNew = 0,
    /// Evict the oldest unread notification (allowed only for `AbantoIpcKind::Event`).
    DropOldestEvent = 1,
}

/// Explicit permission bits governing an IPC capability grant.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoIpcRights(pub u32);

impl AbantoIpcRights {
    /// Permission to enqueue messages onto the target endpoint.
    pub const SEND: Self = Self(1 << 0);
    /// Permission to dequeue messages from the target endpoint.
    pub const RECEIVE: Self = Self(1 << 1);
    /// Permission to duplicate and delegate a subset of these rights.
    pub const DELEGATE: Self = Self(1 << 2);
    /// Permission to attach a bounded shared-memory descriptor.
    pub const SHARE_MEMORY: Self = Self(1 << 3);
    /// Permission to subscribe to asynchronous endpoint events.
    pub const SUBSCRIBE: Self = Self(1 << 4);

    /// Returns `true` if `self` contains every bit specified in `required`.
    #[inline]
    pub const fn contains(self, required: Self) -> bool {
        (self.0 & required.0) == required.0
    }
}

/// Result status returned by IPC transport and validation routines.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoIpcError {
    /// Operation completed without error.
    Ok = 0,
    /// Envelope magic tag did not match `ABANTO_IPC_ENVELOPE_MAGIC`.
    InvalidMagic = 1,
    /// Remote peer does not support the requested major protocol version.
    VersionMismatch = 2,
    /// Supplied capability token is empty, revoked, or lacks required rights.
    PermissionDenied = 3,
    /// Target endpoint does not exist or has been closed.
    EndpointClosed = 4,
    /// Target endpoint queue is full under `AbantoQueuePolicy::RejectNew`.
    QueueFull = 5,
    /// Operation exceeded its caller-specified timeout deadline (nanoseconds).
    TimedOut = 6,
    /// Payload length exceeded `ABANTO_IPC_MAX_INLINE_BYTES`.
    PayloadTooLarge = 7,
    /// Shared-memory grant violated page alignment, bounds, overflow, or reserved rules.
    InvalidMemoryWindow = 8,
    /// Sender attempted to attach more than `ABANTO_IPC_MAX_ATTACHED_CAPS` tokens.
    TooManyCapabilities = 9,
    /// Queue policy, kind, flags, or reserved fields violated protocol invariants.
    PolicyViolation = 10,
}

/// Version negotiation record exchanged before domain-specific traffic.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoVersionOffer {
    /// Major protocol version offered by the initiating domain.
    pub major: u16,
    /// Minimum compatible minor version accepted by the initiator.
    pub min_minor: u16,
    /// Highest minor version implemented by the initiator.
    pub max_minor: u16,
    /// Reserved for future feature-flag negotiation (must be zero in v1.x).
    pub reserved: u16,
}

impl AbantoVersionOffer {
    /// Negotiates the highest mutually supported minor version within the same major version.
    pub const fn negotiate(self, peer: Self) -> Result<(u16, u16), AbantoIpcError> {
        if self.major != peer.major {
            return Err(AbantoIpcError::VersionMismatch);
        }
        let low = if self.min_minor > peer.min_minor {
            self.min_minor
        } else {
            peer.min_minor
        };
        let high = if self.max_minor < peer.max_minor {
            self.max_minor
        } else {
            peer.max_minor
        };
        if low > high {
            Err(AbantoIpcError::VersionMismatch)
        } else {
            Ok((self.major, high))
        }
    }
}

/// Bounded zero-copy shared memory descriptor attached to an IPC exchange.
///
/// The kernel enforces that the backing frames are mapped exclusively with the
/// declared rights and remain immutable to unauthorized domains.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoSharedWindow {
    /// Kernel-assigned region handle.
    pub region_handle: u64,
    /// Byte length of the shared window (must be a non-zero multiple of the active granule).
    pub byte_len: u64,
    /// Starting offset within the region visible to the receiver.
    pub offset: u64,
    /// Access flags (`ABANTO_SHMEM_FLAG_*`).
    pub access_flags: u32,
    /// Reserved alignment padding (must be zero).
    pub reserved: u32,
}

impl AbantoSharedWindow {
    /// Validates baseline 4 KiB alignment, bounds overflow, flags, and non-zero size invariants.
    #[inline]
    pub const fn validate(&self) -> Result<(), AbantoIpcError> {
        self.validate_for_granule(4096)
    }

    /// Validates shared-memory window invariants against an explicit power-of-two `granule_bytes`.
    pub const fn validate_for_granule(&self, granule_bytes: u64) -> Result<(), AbantoIpcError> {
        if self.region_handle == 0 || self.byte_len == 0 || self.reserved != 0 {
            return Err(AbantoIpcError::InvalidMemoryWindow);
        }
        if granule_bytes == 0 || !granule_bytes.is_power_of_two() {
            return Err(AbantoIpcError::InvalidMemoryWindow);
        }
        let mask = granule_bytes - 1;
        if (self.byte_len & mask) != 0 || (self.offset & mask) != 0 {
            return Err(AbantoIpcError::InvalidMemoryWindow);
        }
        if self.offset.checked_add(self.byte_len).is_none() {
            return Err(AbantoIpcError::InvalidMemoryWindow);
        }
        if (self.access_flags & !ABANTO_SHMEM_FLAGS_KNOWN_MASK) != 0 {
            return Err(AbantoIpcError::InvalidMemoryWindow);
        }
        // `FLAG_BORROWED` and full `TRANSFER` are mutually exclusive page-grant modes.
        if (self.access_flags & ABANTO_SHMEM_FLAG_BORROWED) != 0
            && (self.access_flags & ABANTO_SHMEM_FLAG_TRANSFER) != 0
        {
            return Err(AbantoIpcError::InvalidMemoryWindow);
        }
        Ok(())
    }

    /// Returns `true` when this window represents an exclusive zero-copy [`FLAG_BORROWED`] grant.
    #[inline]
    pub const fn is_borrowed(&self) -> bool {
        (self.access_flags & ABANTO_SHMEM_FLAG_BORROWED) != 0
    }
}

/// Opaque fastpath doorbell handle signaling a lock-free SPSC ring without payload copying.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AbantoDoorbellId(pub u64);

impl AbantoDoorbellId {
    /// Sentinel value representing an unbound doorbell.
    pub const NONE: Self = Self(0);

    /// Returns `true` when the handle references a live fastpath doorbell.
    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Zero-copy wire descriptor binding a lock-free SPSC ring to a [`FLAG_BORROWED`] shared window.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoSpscRingDesc {
    /// Protocol magic (`ABANTO_SPSC_MAGIC`).
    pub magic: u32,
    /// Power-of-two slot capacity (`>= 2`).
    pub slot_count: u32,
    /// Fixed descriptor slot stride in bytes.
    pub slot_bytes: u32,
    /// Reserved alignment padding (must be zero).
    pub reserved: u32,
    /// Fastpath doorbell notified on producer/consumer state transitions.
    pub doorbell_id: AbantoDoorbellId,
    /// Zero-copy capability-checked backing shared window (`FLAG_BORROWED`).
    pub window: AbantoSharedWindow,
}

impl AbantoSpscRingDesc {
    /// Validates SPSC capacity, stride, magic, doorbell, and backing shared window alignment.
    pub const fn validate(&self, granule_bytes: u64) -> Result<(), AbantoIpcError> {
        if self.magic != ABANTO_SPSC_MAGIC || self.reserved != 0 {
            return Err(AbantoIpcError::PolicyViolation);
        }
        if self.slot_count < 2 || !self.slot_count.is_power_of_two() || self.slot_bytes == 0 {
            return Err(AbantoIpcError::PolicyViolation);
        }
        if !self.doorbell_id.is_valid() {
            return Err(AbantoIpcError::PermissionDenied);
        }
        self.window.validate_for_granule(granule_bytes)
    }
}

/// Zero-unsafe, zero-heap lock-free Single-Producer Single-Consumer (SPSC) atomic ring index.
///
/// Uses `Acquire`/`Release` memory ordering so producer and consumer domains coordinate
/// shared ring slots and fastpath doorbell kicks with zero locks and zero bounce copies.
#[derive(Debug)]
pub struct LockFreeSpscIndex {
    capacity: usize,
    head: AtomicUsize,
    tail: AtomicUsize,
    doorbell_kicks: AtomicU64,
}

impl LockFreeSpscIndex {
    /// Creates an empty lock-free SPSC index for `capacity` slots (`capacity >= 2`).
    pub const fn new(capacity: usize) -> Self {
        Self {
            capacity,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            doorbell_kicks: AtomicU64::new(0),
        }
    }

    /// Configured ring slot capacity.
    #[inline]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Returns the number of committed slots currently queued for the consumer.
    #[inline]
    pub fn len(&self) -> usize {
        let tail = self.tail.load(Ordering::Acquire);
        let head = self.head.load(Ordering::Acquire);
        tail.wrapping_sub(head)
    }

    /// Returns `true` when zero unread slots remain.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Reserves the next physical slot index `(slot_index, next_tail)` if the ring is not full.
    #[inline]
    pub fn try_acquire_write_slot(&self) -> Option<(usize, usize)> {
        if self.capacity == 0 {
            return None;
        }
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= self.capacity {
            return None;
        }
        Some((tail % self.capacity, tail.wrapping_add(1)))
    }

    /// Publishes a previously reserved producer write with `Release` barrier ordering
    /// and increments the fastpath doorbell signal counter.
    #[inline]
    pub fn commit_write(&self, next_tail: usize) -> u64 {
        self.tail.store(next_tail, Ordering::Release);
        self.doorbell_kicks.fetch_add(1, Ordering::Release).wrapping_add(1)
    }

    /// Inspects the oldest unread slot `(slot_index, next_head)` with `Acquire` ordering.
    #[inline]
    pub fn try_acquire_read_slot(&self) -> Option<(usize, usize)> {
        if self.capacity == 0 {
            return None;
        }
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        Some((head % self.capacity, head.wrapping_add(1)))
    }

    /// Advances the consumer cursor with `Release` ordering after reading a slot.
    #[inline]
    pub fn commit_read(&self, next_head: usize) {
        self.head.store(next_head, Ordering::Release);
    }

    /// Returns the cumulative count of lock-free fastpath doorbell kicks emitted.
    #[inline]
    pub fn doorbell_kicks(&self) -> u64 {
        self.doorbell_kicks.load(Ordering::Acquire)
    }
}

/// Zero-heap, zero-unsafe lock-free SPSC byte ring built on [`LockFreeSpscIndex`].
///
/// Transfers raw serial/keyboard bytes and console output between Ring-0 hardware
/// UART polling and Ring-3 `abanto-os.aos` with zero locks and zero bounce buffers.
#[repr(C, align(8))]
#[derive(Debug)]
pub struct AbantoSpscByteRing {
    index: LockFreeSpscIndex,
    slots: [AtomicU8; ABANTO_CONSOLE_RING_CAPACITY],
}

impl Default for AbantoSpscByteRing {
    fn default() -> Self {
        Self::new()
    }
}

impl AbantoSpscByteRing {
    /// Creates an empty statically initialized zero-copy console byte ring.
    pub const fn new() -> Self {
        const ZERO_BYTE: AtomicU8 = AtomicU8::new(0);
        Self {
            index: LockFreeSpscIndex::new(ABANTO_CONSOLE_RING_CAPACITY),
            slots: [ZERO_BYTE; ABANTO_CONSOLE_RING_CAPACITY],
        }
    }

    /// Attempts to enqueue one byte without blocking. Returns `false` when full.
    #[inline]
    pub fn try_push_byte(&self, byte: u8) -> bool {
        let Some((slot, next_tail)) = self.index.try_acquire_write_slot() else {
            return false;
        };
        self.slots[slot].store(byte, Ordering::Relaxed);
        let _ = self.index.commit_write(next_tail);
        true
    }

    /// Attempts to dequeue the oldest unread byte without blocking.
    #[inline]
    pub fn try_pop_byte(&self) -> Option<u8> {
        let (slot, next_head) = self.index.try_acquire_read_slot()?;
        let byte = self.slots[slot].load(Ordering::Relaxed);
        self.index.commit_read(next_head);
        Some(byte)
    }

    /// Pushes as many bytes from `src` as fit, returning the count committed.
    pub fn push_slice(&self, src: &[u8]) -> usize {
        let mut pushed = 0usize;
        while pushed < src.len() {
            if !self.try_push_byte(src[pushed]) {
                break;
            }
            pushed += 1;
        }
        pushed
    }

    /// Number of unread bytes currently queued in the ring.
    #[inline]
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Returns `true` when zero unread bytes remain.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Cumulative lock-free producer doorbell kicks emitted by this ring.
    #[inline]
    pub fn doorbell_kicks(&self) -> u64 {
        self.index.doorbell_kicks()
    }
}

/// Shared zero-copy ABI mailbox bridging Ring-0 UART I/O and Ring-3 `abanto-os.aos` CLI.
///
/// Ring-0 pushes raw UART/keyboard bytes into `input_ring` and drains `tx_ring` to serial;
/// Ring-3 executes all `ABANTO-CLI` parsing, AFS mutations, and `apm` inspection logic.
#[repr(C, align(8))]
#[derive(Debug)]
pub struct AbantoConsoleMailbox {
    /// Protocol magic (`ABANTO_CONSOLE_MAILBOX_MAGIC`).
    pub magic: u32,
    /// Mailbox layout version (`1`).
    pub version: u16,
    /// Active hardware architecture (`1=x86_64`, `2=aarch64`, `3=riscv64`).
    pub arch_id: u16,
    /// Active kernel page-table root physical address (`CR3`/`TTBR0`/`satp`).
    pub root_phys: u64,
    /// Isolated Ring-3 `abanto-os.aos` ASID.
    pub aos_asid: u32,
    /// Isolated Ring-3 `asutra-gui.aui` ASID.
    pub aui_asid: u32,
    /// Isolated Ring-3 `hello-world.aep` ASID.
    pub aep_asid: u32,
    /// Active boot mode tag.
    pub boot_mode: u32,
    /// `FLAG_BORROWED` shared-window descriptor backing this console mailbox.
    pub granted_window: AbantoSharedWindow,
    /// Zero-copy RX ring: Ring-0 UART/keyboard producer -> Ring-3 `abanto-os.aos` consumer.
    pub input_ring: AbantoSpscByteRing,
    /// Zero-copy TX ring: Ring-3 `abanto-os.aos` producer -> Ring-0 UART consumer.
    pub tx_ring: AbantoSpscByteRing,
    /// Number of commands executed inside Ring-3 `abanto-os.aos`.
    pub rx_commands_handled: u64,
    /// Reserved alignment padding (must be zero).
    pub reserved: u64,
}

impl AbantoConsoleMailbox {
    /// Constructs a statically initialized mailbox bound to a `FLAG_BORROWED` window.
    pub const fn new(
        arch_id: u16,
        root_phys: u64,
        aos_asid: u32,
        aui_asid: u32,
        aep_asid: u32,
        boot_mode: u32,
        granted_window: AbantoSharedWindow,
    ) -> Self {
        Self {
            magic: ABANTO_CONSOLE_MAILBOX_MAGIC,
            version: 1,
            arch_id,
            root_phys,
            aos_asid,
            aui_asid,
            aep_asid,
            boot_mode,
            granted_window,
            input_ring: AbantoSpscByteRing::new(),
            tx_ring: AbantoSpscByteRing::new(),
            rx_commands_handled: 0,
            reserved: 0,
        }
    }

    /// Validates mailbox magic, version, and backing `FLAG_BORROWED` window invariants.
    #[inline]
    pub const fn validate(&self) -> bool {
        self.magic == ABANTO_CONSOLE_MAILBOX_MAGIC
            && self.version == 1
            && self.reserved == 0
            && self.granted_window.is_borrowed()
    }
}

/// Entry-point signature exported by Ring-3 `abanto-os.aos` for interactive console polling.
pub type AbantoOsConsoleEntry = extern "C" fn(*mut AbantoConsoleMailbox) -> u32;

/// Fixed 64-byte ABI header prefixed to every ABANTO IPC envelope.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoIpcHeader {
    /// Magic value; must equal `ABANTO_IPC_ENVELOPE_MAGIC`.
    pub magic: u32,
    /// Protocol major version.
    pub version_major: u16,
    /// Protocol minor version.
    pub version_minor: u16,
    /// Message kind discriminant (`AbantoIpcKind`).
    pub kind: u16,
    /// Number of valid inline payload bytes following this header.
    pub payload_len: u16,
    /// Number of attached capability tokens (`0..=ABANTO_IPC_MAX_ATTACHED_CAPS`).
    pub cap_count: u8,
    /// Queue saturation policy (`AbantoQueuePolicy`).
    pub queue_policy: u8,
    /// Reserved header flags (must be zero in v1.x).
    pub flags: u16,
    /// Originating endpoint handle (filled/verified by kernel transport).
    pub sender: AbantoEndpointId,
    /// Destination endpoint handle.
    pub receiver: AbantoEndpointId,
    /// Correlation token pairing a `Request` with its `Reply`.
    pub correlation_id: u64,
    /// Relative timeout in nanoseconds (`0` = poll, `u64::MAX` = infinite).
    pub timeout_ns: u64,
    /// Caller-defined operation code scoped to the receiving service contract.
    pub opcode: u32,
    /// Reserved alignment padding (must be zero in v1.x).
    pub reserved_pad: u32,
    /// Capability token authorizing this transmission.
    pub auth_token: AbantoCapToken,
}

impl AbantoIpcHeader {
    /// Returns `Ok(())` when the header satisfies all protocol v1.x wire invariants.
    pub const fn validate(&self) -> Result<(), AbantoIpcError> {
        if self.magic != ABANTO_IPC_ENVELOPE_MAGIC {
            return Err(AbantoIpcError::InvalidMagic);
        }
        if self.version_major != ABANTO_IPC_VERSION_MAJOR {
            return Err(AbantoIpcError::VersionMismatch);
        }
        if self.kind < 1 || self.kind > 6 {
            return Err(AbantoIpcError::PolicyViolation);
        }
        if (self.payload_len as usize) > ABANTO_IPC_MAX_INLINE_BYTES {
            return Err(AbantoIpcError::PayloadTooLarge);
        }
        if (self.cap_count as usize) > ABANTO_IPC_MAX_ATTACHED_CAPS {
            return Err(AbantoIpcError::TooManyCapabilities);
        }
        if self.queue_policy > (AbantoQueuePolicy::DropOldestEvent as u8) {
            return Err(AbantoIpcError::PolicyViolation);
        }
        if self.queue_policy == (AbantoQueuePolicy::DropOldestEvent as u8)
            && self.kind != (AbantoIpcKind::Event as u16)
        {
            return Err(AbantoIpcError::PolicyViolation);
        }
        if self.flags != 0 || self.reserved_pad != 0 {
            return Err(AbantoIpcError::PolicyViolation);
        }
        Ok(())
    }
}

/// Complete fixed-size inline IPC frame passed across protection boundaries.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug)]
pub struct AbantoIpcEnvelope {
    /// Fixed protocol header.
    pub header: AbantoIpcHeader,
    /// Attached capability slots valid up to `header.cap_count`.
    pub caps: [AbantoCapToken; ABANTO_IPC_MAX_ATTACHED_CAPS],
    /// Inline message bytes valid up to `header.payload_len`.
    pub payload: [u8; ABANTO_IPC_MAX_INLINE_BYTES],
}

// Compile-time wire layout assertions.
const _: [(); 8] = [(); size_of::<AbantoVersionOffer>()];
const _: [(); 64] = [(); size_of::<AbantoIpcHeader>()];
const _: [(); 8] = [(); align_of::<AbantoIpcHeader>()];
const _: [(); 32] = [(); size_of::<AbantoSharedWindow>()];
const _: [(); 56] = [(); size_of::<AbantoSpscRingDesc>()];
const _: [(); 8] = [(); align_of::<AbantoSpscRingDesc>()];
const _: [(); 352] = [(); size_of::<AbantoIpcEnvelope>()];
const _: [(); 8] = [(); align_of::<AbantoIpcEnvelope>()];

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_hdr() -> AbantoIpcHeader {
        AbantoIpcHeader {
            magic: ABANTO_IPC_ENVELOPE_MAGIC,
            version_major: ABANTO_IPC_VERSION_MAJOR,
            version_minor: ABANTO_IPC_VERSION_MINOR,
            kind: AbantoIpcKind::Request as u16,
            payload_len: 16,
            cap_count: 1,
            queue_policy: AbantoQueuePolicy::RejectNew as u8,
            flags: 0,
            sender: AbantoEndpointId(1),
            receiver: AbantoEndpointId(2),
            correlation_id: 99,
            timeout_ns: ABANTO_IPC_TIMEOUT_POLL,
            opcode: 7,
            reserved_pad: 0,
            auth_token: AbantoCapToken::EMPTY,
        }
    }

    #[test]
    fn header_size_and_validation() {
        let hdr = valid_hdr();
        assert_eq!(size_of::<AbantoIpcHeader>(), 64);
        assert_eq!(hdr.validate(), Ok(()));

        let mut bad_flags = hdr;
        bad_flags.flags = 1;
        assert_eq!(bad_flags.validate(), Err(AbantoIpcError::PolicyViolation));

        let mut bad_kind = hdr;
        bad_kind.kind = 99;
        assert_eq!(bad_kind.validate(), Err(AbantoIpcError::PolicyViolation));
    }

    #[test]
    fn shared_window_granule_and_overflow_checks() {
        let w = AbantoSharedWindow {
            region_handle: 1,
            byte_len: 16_384,
            offset: 16_384,
            access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE,
            reserved: 0,
        };
        assert_eq!(w.validate_for_granule(16_384), Ok(()));
        assert_eq!(
            w.validate_for_granule(65_536),
            Err(AbantoIpcError::InvalidMemoryWindow)
        );

        let mut overflow = w;
        overflow.offset = u64::MAX - 4095;
        overflow.byte_len = 8192;
        assert_eq!(overflow.validate(), Err(AbantoIpcError::InvalidMemoryWindow));

        let mut bad_reserved = w;
        bad_reserved.reserved = 1;
        assert_eq!(
            bad_reserved.validate(),
            Err(AbantoIpcError::InvalidMemoryWindow)
        );
    }

    #[test]
    fn version_negotiation_matrix() {
        let a = AbantoVersionOffer {
            major: 1,
            min_minor: 0,
            max_minor: 3,
            reserved: 0,
        };
        let b = AbantoVersionOffer {
            major: 1,
            min_minor: 1,
            max_minor: 2,
            reserved: 0,
        };
        assert_eq!(a.negotiate(b), Ok((1, 2)));

        let incompatible = AbantoVersionOffer {
            major: 2,
            min_minor: 0,
            max_minor: 0,
            reserved: 0,
        };
        assert_eq!(a.negotiate(incompatible), Err(AbantoIpcError::VersionMismatch));
    }

    #[test]
    fn flag_borrowed_and_lock_free_spsc_index_work() {
        let borrowed = AbantoSharedWindow {
            region_handle: 11,
            byte_len: 4096,
            offset: 0,
            access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE | FLAG_BORROWED,
            reserved: 0,
        };
        assert!(borrowed.is_borrowed());
        assert_eq!(borrowed.validate(), Ok(()));

        // Simultaneous BORROWED | TRANSFER must be rejected cleanly.
        let mut ambiguous = borrowed;
        ambiguous.access_flags |= ABANTO_SHMEM_FLAG_TRANSFER;
        assert_eq!(ambiguous.validate(), Err(AbantoIpcError::InvalidMemoryWindow));

        let ring_desc = AbantoSpscRingDesc {
            magic: ABANTO_SPSC_MAGIC,
            slot_count: 8,
            slot_bytes: 32,
            reserved: 0,
            doorbell_id: AbantoDoorbellId(3),
            window: borrowed,
        };
        assert_eq!(ring_desc.validate(4096), Ok(()));

        let idx = LockFreeSpscIndex::new(4);
        assert!(idx.is_empty());
        let (slot0, nt0) = idx.try_acquire_write_slot().expect("slot 0");
        assert_eq!(slot0, 0);
        assert_eq!(idx.commit_write(nt0), 1);
        assert_eq!(idx.len(), 1);
        let (r0, nh0) = idx.try_acquire_read_slot().expect("read 0");
        assert_eq!(r0, 0);
        idx.commit_read(nh0);
        assert!(idx.is_empty());
    }

    #[test]
    fn console_spsc_byte_ring_and_mailbox_work() {
        let win = AbantoSharedWindow {
            region_handle: 42,
            byte_len: 4096,
            offset: 0,
            access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE | FLAG_BORROWED,
            reserved: 0,
        };
        let mb = AbantoConsoleMailbox::new(1, 0x10_2000, 1, 2, 3, 1, win);
        assert!(mb.validate());
        assert_eq!(mb.input_ring.push_slice(b"help\n"), 5);
        assert_eq!(mb.input_ring.len(), 5);
        assert_eq!(mb.input_ring.doorbell_kicks(), 5);

        let mut out = [0u8; 5];
        for slot in &mut out {
            *slot = mb.input_ring.try_pop_byte().expect("byte present");
        }
        assert_eq!(&out, b"help\n");
        assert!(mb.input_ring.is_empty());
        assert_eq!(mb.input_ring.try_pop_byte(), None);

        // Verify backpressure at exact capacity (256 bytes).
        let mut i = 0usize;
        while i < ABANTO_CONSOLE_RING_CAPACITY {
            assert!(mb.tx_ring.try_push_byte(i as u8));
            i += 1;
        }
        assert!(!mb.tx_ring.try_push_byte(0xEE));
        assert_eq!(mb.tx_ring.try_pop_byte(), Some(0));
        assert!(mb.tx_ring.try_push_byte(0xEE));
    }
}
