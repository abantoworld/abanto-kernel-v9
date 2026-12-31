// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AK)
// Crate: abanto-drivers (Independent Driver System)
// Phase: Wave 2 Universal Driver Framework — Original Isolated Driver Supervisor
// Status: ZERO-HEAP #![no_std] FOUNDATION — Manifest validator, fault containment, and quarantine
//         registry (hardware PCIe/SoC drivers for GPU/USB/NVMe/Wi-Fi/Audio pending real HW bring-up).

//! `ABANTO-DRIVERS` universal isolated driver framework crate root.

#![no_std]

pub mod adm8_modules;
pub mod afs_ultima;
pub mod crypto;
pub mod devices;
pub mod nvme_ipc;
pub mod registry;
pub mod rs512_480;

pub use adm8_modules::{
    activate_probed_drivers, register_core_adm8_modules, Adm8DriverModuleSpec, ADM8_AFS_ULTIMA,
    ADM8_AUDIO, ADM8_GPU, ADM8_INPUT, ADM8_NETWORK, ADM8_NVME, ADM8_POWER, ADM8_PROBE_AFS_ULTIMA,
    ADM8_PROBE_AUDIO, ADM8_PROBE_GPU, ADM8_PROBE_INPUT, ADM8_PROBE_NETWORK, ADM8_PROBE_NVME,
    ADM8_PROBE_POWER, ADM8_PROBE_USB, ADM8_USB, CORE_ADM8_MODULES, UNIFIED_ADM8_BUNDLE_NAME,
    UNIFIED_ADM8_MODULES,
};
pub use devices::{
    AsutraAudioRing, AsutraCommandRing, AsutraInputRing, AsutraNetRing, AudioZeroCopyGrant,
    GopScanoutInfo, GpuDrawCommand, NetDmaFrameDesc, NvmeAdmError, NvmeCqEntry, NvmeOpcode,
    NvmeQueuePair, NvmeSqEntry, PcmStereoFrame, UnifiedInputEvent, UnifiedInputRouter, UsbHidEvent,
    UsbHidKind, VirtioGpuCmdType, VirtioGpuCtrlHdr, VirtioNetHdr, XhciTrb,
    ASUTRA_AUDIO_RING_FRAMES, ASUTRA_CMD_RING_CAP, ASUTRA_INPUT_RING_CAP, ASUTRA_NET_RING_CAP,
    AUDIO_CHANNELS, AUDIO_SAMPLE_RATE_HZ, NET_FRAME_MAX_BYTES, NVME_BLOCK_BYTES_4KN,
    NVME_QUEUE_DEPTH, UNIFIED_INPUT_CAP,
};
pub use afs_ultima::{
    abantofs_driver_manifest, hot_swap_v24_to_v25, rs512_480_can_recover, AeadBlockSeal,
    AfsUltimaError, AfsUltimaSubsystem, AfsUltimaSuperblock, Dme2Db, Dme2Record, Sha3MerkleProof,
    ABANTOFS_V24_REV, ABANTOFS_V25_REV, AEAD_NONCE_BYTES, AEAD_TAG_BYTES, AFS_HORIZON_YEAR,
    AFS_ULTIMA_ALL_SUBSYSTEMS_MASK, AFS_ULTIMA_MAGIC, MAX_DME2_RECORDS, MAX_MERKLE_DEPTH,
    RS_DATA_SHARDS, RS_PARITY_SHARDS, RS_TOTAL_SHARDS, SHA3_256_BYTES,
};
pub use crypto::{
    build_merkle_proof, chacha20_block, chacha20_poly1305_decrypt_in_place,
    chacha20_poly1305_encrypt_in_place, chacha20_quarter_round, chacha20_xor_in_place,
    compute_merkle_root, ct_eq_16, keccak_f1600, poly1305_mac, sha3_256, sha3_256_leaf,
    sha3_256_pair, verify_merkle_proof, CryptoError, Poly1305, Sha3_256, AEAD_KEY_BYTES,
    MAX_MERKLE_LEAVES,
};
pub use nvme_ipc::{NvmeBlockIoRequest, NvmeIpcClient, NvmeIpcOpcode};
pub use rs512_480::{
    gf256_add, gf256_inv, gf256_mul, gf256_pow, rs255_223_decode_erasures, rs255_223_encode,
    rs256_240_decode_erasures, rs256_240_encode, rs512_480_decode_erasures, rs512_480_encode,
    RsError, GF256_POLY, RS255_DATA_SHARDS, RS255_PARITY_SHARDS, RS255_TOTAL_SHARDS,
    RS256_DATA_SHARDS, RS256_PARITY_SHARDS, RS256_TOTAL_SHARDS, RS512_DATA_SHARDS,
    RS512_PARITY_SHARDS, RS512_TOTAL_SHARDS,
};
pub use abanto_driver_api::{
    AbantoDmaBufferDesc, AbantoDmaDirection, AbantoDriverCategory, AbantoDriverFaultReport,
    AbantoDriverFaultReportV2, AbantoDriverIsolation, AbantoDriverManifest, AbantoPlatformBusMatch,
    ABANTO_DRIVER_API_MAJOR, ABANTO_DRIVER_API_MINOR,
};
pub use registry::{
    validate_manifest, DriverHealth, DriverRegistry, DriverRegistryError, DriverSlot,
    QuarantineReason, ABANTO_DRIVER_MAGIC, DEFAULT_RESTART_BUDGET, MAX_DRIVERS,
};
