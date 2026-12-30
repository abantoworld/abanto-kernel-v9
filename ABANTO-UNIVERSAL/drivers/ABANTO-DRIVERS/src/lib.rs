// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AUK)
// Crate: abanto-drivers (Independent Driver System)
// Phase: Phase 1 — Skeleton Only
// Status: NOT IMPLEMENTED — HAL binding and hardware drivers (NVMe, GPU, USB, Wi-Fi, Audio) scheduled for Phase 3 & Phase 8.

//! `ABANTO-DRIVERS` universal isolated driver framework crate root.

#![no_std]

pub use auk_driver_api::{
    AukDmaBufferDesc, AukDmaDirection, AukDriverCategory, AukDriverFaultReport,
    AukDriverIsolation, AukDriverManifest, AUK_DRIVER_API_MAJOR, AUK_DRIVER_API_MINOR,
};
