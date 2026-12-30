// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`*.adm` · ADM8 · Six First-Wave Isolated Ring-3 Drivers)
// Environment: #![no_std], zero unsafe, zero alloc

//! Canonical first-wave isolated Ring-3 hardware drivers (`*.adm` / `ADM8`):
//! - [`nvme_adm`] (`abanto-nvme.adm`): PCIe BAR0 NVMe 4Kn submission/completion rings
//! - [`usb_xhci_adm`] (`abanto-usb.adm`): USB xHCI & HID `AsutraInputRing`
//! - [`net_virtio_adm`] (`abanto-net.adm`): VirtIO-Net / Ethernet / Wi-Fi `AsutraNetRing`
//! - [`gpu_adm`] (`abanto-gpu.adm`): GOP/Framebuffer + VirtIO-GPU `AsutraCommandRing`
//! - [`audio_adm`] (`abanto-audio.adm`): 48kHz stereo PCM `AsutraAudioRing`
//! - [`input_adm`] (`abanto-input.adm`): Unified Keyboard/Mouse/Touch router

pub mod audio_adm;
pub mod gpu_adm;
pub mod input_adm;
pub mod net_virtio_adm;
pub mod nvme_adm;
pub mod usb_xhci_adm;

pub use audio_adm::{
    AsutraAudioRing, AudioZeroCopyGrant, PcmStereoFrame, ASUTRA_AUDIO_RING_FRAMES, AUDIO_CHANNELS,
    AUDIO_SAMPLE_RATE_HZ,
};
pub use gpu_adm::{
    AsutraCommandRing, GopScanoutInfo, GpuDrawCommand, VirtioGpuCmdType, VirtioGpuCtrlHdr,
    ASUTRA_CMD_RING_CAP,
};
pub use input_adm::{UnifiedInputEvent, UnifiedInputRouter, UNIFIED_INPUT_CAP};
pub use net_virtio_adm::{
    AsutraNetRing, NetDmaFrameDesc, VirtioNetHdr, ASUTRA_NET_RING_CAP, NET_FRAME_MAX_BYTES,
};
pub use nvme_adm::{
    NvmeAdmError, NvmeCqEntry, NvmeOpcode, NvmeQueuePair, NvmeSqEntry, NVME_BLOCK_BYTES_4KN,
    NVME_QUEUE_DEPTH,
};
pub use usb_xhci_adm::{
    AsutraInputRing, UsbHidEvent, UsbHidKind, XhciTrb, ASUTRA_INPUT_RING_CAP,
};
