// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AK)
// Crate: abanto-os (Independent Core 02)
// Phase: Wave 2 Core 02 — Original Headless-First #![no_std] OS Services
// Status: ZERO-HEAP #![no_std] CORE AUTHORED — Original ABANTO Filing Store (AFS), ServiceManager,
//         Network Channel Table, and APKG verifier (zero GUI dependency, zero foreign OS syntax).

//! `ABANTO-OS` independent operating system services layer.
//!
//! Headless-first guarantee: `abanto-os` never depends on `ASUTRA-GUI`.

#![no_std]

pub mod afs;
pub mod apkg;
pub mod apm;
pub mod console;
pub mod fs_client;
pub mod mesh;
pub mod net;
pub mod service;

pub use afs::{
    AfsError, AfsStore, AfsVolumeHeader, AFS_ACCESS_APPEND, AFS_ACCESS_EXEC, AFS_ACCESS_IMMUTABLE,
    AFS_ACCESS_READ, AFS_ACCESS_WRITE, MAX_AFS_NODES,
};
pub use console::{Ring3OsConsole, CONSOLE_LINE_MAX, CONSOLE_PROMPT, MAX_CONSOLE_ENTRIES};
pub use apkg::{validate_package, ApkgError, APKG_FLAG_HEADLESS_OK, APKG_FLAG_REQUIRES_GUI};
pub use apm::{
    ApmError, ApmHotSwapManager, ApmSlot, HotSwapOutcome, HotSwapPhase, ABANTOFS_APM_SLOT_ID,
    MAX_APM_SLOTS,
};
pub use abanto_os_api::{
    AbantoNetProtocol, AbantoPkgHeader, AbantoServiceRegistration, AbantoServiceRole, AbantoVfsNodeKind,
    AbantoVfsNodeMeta, ABANTO_AFS_SUPER_MAGIC, ABANTO_OS_API_MAJOR, ABANTO_OS_API_MINOR, ABANTO_PKG_HEADER_MAGIC,
};
pub use fs_client::{parse_fs_uri, FsClient, FsClientError, FsScheme, ParsedFsUri};
pub use mesh::{
    MeshError, MeshFrameHeader, MeshFrameKind, MeshPeer, MeshPeerTable, MAX_MESH_PEERS,
    MESH_MAGIC_AB80, MESH_PROTOCOL_VERSION,
};
pub use net::{NetChannel, NetChannelId, NetChannelTable, NetError, MAX_NET_CHANNELS};
pub use service::{
    parse_service_role, ServiceError, ServiceRecord, ServiceRegistry, ServiceState, MAX_OS_SERVICES,
};
