// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-os (`abanto-os.aos` · AOS8 · Ring-3)
// Environment: #![no_std], zero unsafe, zero alloc

//! Thin **`FsClient`** VFS proxy routing `abanto://` and `usb0://` namespace URIs
//! directly to Ring-0 `VfsDispatch` / storage endpoints without caching private
//! kernel state or heap-allocating paths.

use abanto_ipc_protocol::AbantoEndpointId;

/// Supported URI mount schemes routed by the thin `FsClient` proxy.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsScheme {
    /// Primary ABANTO root / AFS24 volume (`abanto://`).
    AbantoRoot = 1,
    /// Removable USB mass-storage namespace (`usb0://`).
    Usb0 = 2,
}

/// Parsed URI view borrowing directly from the caller's byte slice (zero heap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedFsUri<'a> {
    /// Recognized volume scheme (`abanto://` or `usb0://`).
    pub scheme: FsScheme,
    /// Relative sub-path after the scheme prefix.
    pub relative_path: &'a [u8],
}

/// Errors emitted by the thin `FsClient` proxy.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsClientError {
    /// URI did not start with `abanto://` or `usb0://`.
    UnsupportedScheme = 1,
    /// Relative path contained traversal (`..`) or null bytes.
    InvalidPath = 2,
    /// Target storage endpoint has not been bound for the requested scheme.
    VolumeUnmounted = 3,
}

/// Parses an `abanto://` or `usb0://` URI and rejects parent-directory traversal (`..`).
pub fn parse_fs_uri(uri: &[u8]) -> Result<ParsedFsUri<'_>, FsClientError> {
    let (scheme, rest) = if uri.starts_with(b"abanto://") {
        (FsScheme::AbantoRoot, &uri[9..])
    } else if uri.starts_with(b"usb0://") {
        (FsScheme::Usb0, &uri[7..])
    } else {
        return Err(FsClientError::UnsupportedScheme);
    };

    if rest.contains(&0) {
        return Err(FsClientError::InvalidPath);
    }
    // Reject `..` segments to prevent escaping the mounted scheme boundary.
    let mut seg_start = 0usize;
    let mut i = 0usize;
    while i <= rest.len() {
        if i == rest.len() || rest[i] == b'/' {
            let seg = &rest[seg_start..i];
            if seg == b".." {
                return Err(FsClientError::InvalidPath);
            }
            seg_start = i + 1;
        }
        i += 1;
    }

    Ok(ParsedFsUri {
        scheme,
        relative_path: rest,
    })
}

/// Thin Ring-3 proxy mapping `abanto://` and `usb0://` to bound IPC storage endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FsClient {
    abanto_endpoint: AbantoEndpointId,
    usb0_endpoint: AbantoEndpointId,
    routed_ops: u64,
}

impl Default for FsClient {
    fn default() -> Self {
        Self::new()
    }
}

impl FsClient {
    /// Creates an unbound `FsClient` proxy.
    pub const fn new() -> Self {
        Self {
            abanto_endpoint: AbantoEndpointId::NONE,
            usb0_endpoint: AbantoEndpointId::NONE,
            routed_ops: 0,
        }
    }

    /// Binds an IPC storage endpoint to the requested [`FsScheme`].
    pub fn bind_volume(&mut self, scheme: FsScheme, endpoint: AbantoEndpointId) {
        match scheme {
            FsScheme::AbantoRoot => self.abanto_endpoint = endpoint,
            FsScheme::Usb0 => self.usb0_endpoint = endpoint,
        }
    }

    /// Validates `uri` and resolves the destination storage IPC endpoint.
    pub fn resolve<'a>(
        &mut self,
        uri: &'a [u8],
    ) -> Result<(ParsedFsUri<'a>, AbantoEndpointId), FsClientError> {
        let parsed = parse_fs_uri(uri)?;
        let ep = match parsed.scheme {
            FsScheme::AbantoRoot => self.abanto_endpoint,
            FsScheme::Usb0 => self.usb0_endpoint,
        };
        if !ep.is_valid() {
            return Err(FsClientError::VolumeUnmounted);
        }
        self.routed_ops = self.routed_ops.saturating_add(1);
        Ok((parsed, ep))
    }

    /// Total number of URI lookups routed by this proxy.
    #[inline]
    pub const fn routed_ops(&self) -> u64 {
        self.routed_ops
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_abanto_and_usb0_schemes_and_blocks_traversal() {
        let mut client = FsClient::new();
        client.bind_volume(FsScheme::AbantoRoot, AbantoEndpointId(11));
        client.bind_volume(FsScheme::Usb0, AbantoEndpointId(12));

        let (p1, ep1) = client.resolve(b"abanto://sys/config").expect("abanto ok");
        assert_eq!(p1.scheme, FsScheme::AbantoRoot);
        assert_eq!(p1.relative_path, b"sys/config");
        assert_eq!(ep1, AbantoEndpointId(11));

        let (p2, ep2) = client.resolve(b"usb0://backup/pkg.aep").expect("usb0 ok");
        assert_eq!(p2.scheme, FsScheme::Usb0);
        assert_eq!(ep2, AbantoEndpointId(12));

        assert_eq!(
            client.resolve(b"abanto://sys/../secret"),
            Err(FsClientError::InvalidPath)
        );
        assert_eq!(
            client.resolve(b"http://example.com"),
            Err(FsClientError::UnsupportedScheme)
        );
    }
}
