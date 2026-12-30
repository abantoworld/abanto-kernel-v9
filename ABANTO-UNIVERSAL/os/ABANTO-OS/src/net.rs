// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-os (Independent Core 02 — `abanto-os.aos`)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original bounded network channel table for `ABANTO-OS`.
//!
//! Designed around `AbantoNetProtocol` (`TcpStream`, `UdpDatagram`, `DnsResolver`)
//! and explicit endpoint ownership — zero external socket API conventions.

use abanto_ipc_protocol::AbantoEndpointId;
use abanto_os_api::AbantoNetProtocol;

/// Maximum concurrent network channels tracked in static OS memory.
pub const MAX_NET_CHANNELS: usize = 32;

/// Unique opaque identifier assigned to an open ABANTO network channel.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NetChannelId(pub u32);

/// Errors emitted by the ABANTO-OS network channel broker.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    /// Port number was zero.
    InvalidPort = 1,
    /// No free channel slots remain.
    ChannelTableFull = 2,
    /// Target channel identifier was not open.
    ChannelNotOpen = 3,
}

/// Active descriptor for one transport channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetChannel {
    /// Channel identifier.
    pub id: NetChannelId,
    /// Transport protocol family.
    pub protocol: AbantoNetProtocol,
    /// Local port bound to this channel.
    pub local_port: u16,
    /// Owning IPC service endpoint.
    pub owner_endpoint: AbantoEndpointId,
    /// Total bytes queued/sent over this channel.
    pub bytes_tx: u64,
    /// Total bytes received over this channel.
    pub bytes_rx: u64,
    /// Active flag.
    pub active: bool,
}

impl NetChannel {
    const fn empty() -> Self {
        Self {
            id: NetChannelId(0),
            protocol: AbantoNetProtocol::UdpDatagram,
            local_port: 0,
            owner_endpoint: AbantoEndpointId::NONE,
            bytes_tx: 0,
            bytes_rx: 0,
            active: false,
        }
    }
}

/// Fixed-size zero-heap network channel registry.
#[derive(Clone, Copy, Debug)]
pub struct NetChannelTable {
    channels: [NetChannel; MAX_NET_CHANNELS],
    next_id: u32,
}

impl Default for NetChannelTable {
    fn default() -> Self {
        Self::new()
    }
}

impl NetChannelTable {
    /// Creates an empty network channel table.
    pub const fn new() -> Self {
        Self {
            channels: [NetChannel::empty(); MAX_NET_CHANNELS],
            next_id: 1,
        }
    }

    /// Opens a transport channel bound to `owner_endpoint`.
    pub fn open(
        &mut self,
        protocol: AbantoNetProtocol,
        local_port: u16,
        owner_endpoint: AbantoEndpointId,
    ) -> Result<NetChannelId, NetError> {
        if local_port == 0 {
            return Err(NetError::InvalidPort);
        }
        let mut i = 0usize;
        while i < MAX_NET_CHANNELS {
            if !self.channels[i].active {
                let id = NetChannelId(self.next_id);
                self.next_id = self.next_id.wrapping_add(1).max(1);
                self.channels[i] = NetChannel {
                    id,
                    protocol,
                    local_port,
                    owner_endpoint,
                    bytes_tx: 0,
                    bytes_rx: 0,
                    active: true,
                };
                return Ok(id);
            }
            i += 1;
        }
        Err(NetError::ChannelTableFull)
    }

    /// Records transmitted byte accounting on an active channel.
    pub fn record_tx(&mut self, id: NetChannelId, len: u64) -> Result<(), NetError> {
        let mut i = 0usize;
        while i < MAX_NET_CHANNELS {
            if self.channels[i].active && self.channels[i].id == id {
                self.channels[i].bytes_tx = self.channels[i].bytes_tx.saturating_add(len);
                return Ok(());
            }
            i += 1;
        }
        Err(NetError::ChannelNotOpen)
    }

    /// Closes an active network channel.
    pub fn close(&mut self, id: NetChannelId) -> Result<(), NetError> {
        let mut i = 0usize;
        while i < MAX_NET_CHANNELS {
            if self.channels[i].active && self.channels[i].id == id {
                self.channels[i].active = false;
                return Ok(());
            }
            i += 1;
        }
        Err(NetError::ChannelNotOpen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_tracks_and_closes_transport_channels() {
        let mut tbl = NetChannelTable::new();
        let ch = tbl
            .open(AbantoNetProtocol::TcpStream, 8080, AbantoEndpointId(4))
            .expect("opened");
        assert_eq!(tbl.record_tx(ch, 256), Ok(()));
        assert_eq!(tbl.close(ch), Ok(()));
        assert_eq!(tbl.close(ch), Err(NetError::ChannelNotOpen));
    }
}
