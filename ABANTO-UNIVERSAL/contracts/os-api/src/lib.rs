// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AK)
// Contract: abanto-os-api v1.0.0
// Phase: Phase 1 — Foundation Contract (Original Design)
// Status: CONTRACT AUTHORED (OS services & AFS implementation scheduled for Phase 4)

//! Original service, ABANTO-VFS / AFS filesystem, networking, and package-manager
//! contract exposed by `ABANTO-OS`.
//!
//! Independence guarantee: `abanto-os-api` is completely GUI-agnostic and supports
//! headless and CLI-only deployments without loading `ASUTRA-GUI`.

#![no_std]

pub use abanto_ipc_protocol::{AbantoCapToken, AbantoEndpointId};

/// Major version of the ABANTO-OS service API.
pub const ABANTO_OS_API_MAJOR: u16 = 1;

/// Minor version of the ABANTO-OS service API.
pub const ABANTO_OS_API_MINOR: u16 = 0;

/// Magic signature for an original ABANTO File System (AFS) superblock ("AFS9").
pub const ABANTO_AFS_SUPER_MAGIC: u64 = 0x0000_0000_4146_5339;

/// Magic signature for an original ABANTO package manifest ("APKG").
pub const ABANTO_PKG_HEADER_MAGIC: u32 = 0x4150_4B47;

/// Well-known logical service roles registered in the OS Service Manager.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoServiceRole {
    /// Process lifecycle and domain orchestration service.
    ProcessService = 1,
    /// Service discovery and restart supervision service.
    ServiceManager = 2,
    /// Device enumeration and driver binding coordinator.
    DeviceManager = 3,
    /// Capability policy and credential authority.
    SecurityManager = 4,
    /// Power state, battery, and thermal governor.
    PowerManager = 5,
    /// Network interface, routing, TCP/IP, UDP, and DNS stack.
    NetworkManager = 6,
    /// Interactive session tracker (works for CLI, remote, or GUI sessions).
    SessionManager = 7,
    /// Virtual filesystem (ABANTO-VFS) and AFS storage broker.
    StorageService = 8,
    /// Package verification, installation, and rollback service.
    PackageManager = 9,
}

/// Original AFS object classifications (not modeled on POSIX inode types).
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoVfsNodeKind {
    /// Ordered byte stream data object.
    DataStream = 1,
    /// Hierarchical namespace container.
    Catalog = 2,
    /// Symbolic namespace reference.
    Alias = 3,
    /// Bound IPC endpoint exposed through the namespace.
    ServicePortal = 4,
    /// Versioned snapshot anchor managed by AFS journaling.
    SnapshotAnchor = 5,
}

/// Wire-stable metadata record describing a node inside ABANTO-VFS / AFS.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoVfsNodeMeta {
    /// Unique AFS node identifier inside its volume.
    pub node_id: u64,
    /// Logical byte length of the node payload.
    pub byte_size: u64,
    /// Creation time (monotonic nanoseconds since epoch).
    pub created_ns: u64,
    /// Last journaled commit time (monotonic nanoseconds since epoch).
    pub modified_ns: u64,
    /// Journal generation sequence number for crash recovery.
    pub journal_gen: u64,
    /// Node classification (`AbantoVfsNodeKind`).
    pub kind: u16,
    /// Access flags (read/write/execute/append/immutable).
    pub access_flags: u16,
    /// Reserved alignment field.
    pub reserved: u32,
}

/// Transport protocol family exposed by the ABANTO-OS socket contract.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoNetProtocol {
    /// Reliable stream transport (TCP).
    TcpStream = 1,
    /// Connectionless datagram transport (UDP).
    UdpDatagram = 2,
    /// Name resolution query channel (DNS).
    DnsResolver = 3,
}

/// Original ABANTO package header (`APKG`) verified prior to installation.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoPkgHeader {
    /// Must equal `ABANTO_PKG_HEADER_MAGIC`.
    pub magic: u32,
    /// Package format version.
    pub format_version: u16,
    /// Target architecture bitmask (`x86_64`, `AArch64`, `RiscV64`).
    pub arch_mask: u16,
    /// Uncompressed payload size in bytes.
    pub payload_bytes: u64,
    /// Offset to dependency manifest table within the archive.
    pub deps_offset: u64,
    /// Offset to cryptographic signature block within the archive.
    pub signature_offset: u64,
    /// Length of signature block in bytes.
    pub signature_bytes: u32,
    /// Package flags (bit 0 = headless compatible, bit 1 = requires GUI).
    pub flags: u32,
}

/// Service registration request delivered to `ServiceManager`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoServiceRegistration {
    /// Logical service role (`AbantoServiceRole`).
    pub role: u16,
    /// Major contract version served by this instance.
    pub contract_major: u16,
    /// Minor contract version served by this instance.
    pub contract_minor: u16,
    /// Reserved alignment field.
    pub reserved: u16,
    /// IPC endpoint serving requests for this role.
    pub endpoint: AbantoEndpointId,
    /// Capability token proving authority to register this role.
    pub authority_cap: AbantoCapToken,
}

// Compile-time wire layout assertions.
const _: [(); 48] = [(); core::mem::size_of::<AbantoVfsNodeMeta>()];
const _: [(); 8] = [(); core::mem::align_of::<AbantoVfsNodeMeta>()];
const _: [(); 40] = [(); core::mem::size_of::<AbantoPkgHeader>()];
const _: [(); 8] = [(); core::mem::align_of::<AbantoPkgHeader>()];
const _: [(); 24] = [(); core::mem::size_of::<AbantoServiceRegistration>()];
const _: [(); 8] = [(); core::mem::align_of::<AbantoServiceRegistration>()];

