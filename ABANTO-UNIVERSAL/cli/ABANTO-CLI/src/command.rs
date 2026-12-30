// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-cli (Independent Command Line Interface)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original ABANTO structured verb-target CLI grammar (`abanto-cli`).
//!
//! Designed specifically for ABANTO-KERNEL / ABANTO-OS with zero GUI dependency
//! and zero borrowed command grammar from any external operating system shell.

/// Execution privilege profile for an `ABANTO-CLI` session.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliMode {
    /// Standard unprivileged operator console.
    Normal = 0,
    /// Administrative console authorized for service/device control.
    Administrative = 1,
    /// Minimal emergency recovery shell (works without `ASUTRA-GUI`).
    Recovery = 2,
    /// Low-level diagnostic and fault inspection console.
    Debug = 3,
    /// Authenticated headless remote management console.
    Remote = 4,
}

/// Original ABANTO CLI verbs (strictly verb-target grammar).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoVerb {
    /// Display kernel/OS/GUI/architecture status summary.
    Status = 1,
    /// Inspect or control isolated protection domains.
    Domain = 2,
    /// Inspect or supervise ABANTO-OS services.
    Service = 3,
    /// Enumerate or quarantine isolated drivers/devices.
    Device = 4,
    /// Stream bounded Ring-0 recovery diagnostic ring entries.
    Diag = 5,
    /// Request controlled boot/power transition.
    Power = 6,
    /// Inspect AFS storage snapshots and journal generations.
    Store = 7,
    /// Enter or verify system recovery actions.
    Recover = 8,
    /// List catalog entries over `abanto://` or `usb0://` (`ls`).
    StoreList = 9,
    /// Create a new AFS catalog container (`mkdir`).
    StoreMakeCatalog = 10,
    /// Write bytes to an AFS data stream (`write`).
    StoreWrite = 11,
    /// Read bytes from an AFS data stream (`cat`).
    StoreRead = 12,
    /// Remove an AFS entry (`rm`).
    StoreRemove = 13,
    /// Create or seal an AFS snapshot anchor (`snap`).
    StoreSnapshot = 14,
    /// Inspect or query the ABANTO structured store (`db`).
    StoreDatabase = 15,
    /// Execute `apm` live hot-swap actions (`apm`).
    PackageHotSwap = 16,
}

/// Original parsed ABANTO command envelope (zero heap allocation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedCommand<'a> {
    /// Primary ABANTO verb.
    pub verb: AbantoVerb,
    /// Optional target selector (trimmed slice referencing input buffer).
    pub target: &'a [u8],
}

/// Errors produced by the ABANTO command parser and mode gate.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliError {
    /// Input buffer contained only ASCII whitespace.
    EmptyInput = 1,
    /// Leading verb was not part of the original ABANTO grammar.
    UnknownVerb = 2,
    /// Active [`CliMode`] lacks authority for the requested verb.
    ModeDenied = 3,
}

/// Parses and authorizes a single ASCII command line inside `#![no_std]`.
pub fn parse_command(input: &[u8], mode: CliMode) -> Result<ParsedCommand<'_>, CliError> {
    let trimmed = trim_ascii(input);
    if trimmed.is_empty() {
        return Err(CliError::EmptyInput);
    }
    let split = trimmed
        .iter()
        .position(|b| *b == b' ' || *b == b'\t')
        .unwrap_or(trimmed.len());
    let verb_bytes = &trimmed[..split];
    let rest = trim_ascii(&trimmed[split..]);

    let verb = match verb_bytes {
        b"status" => AbantoVerb::Status,
        b"domain" => AbantoVerb::Domain,
        b"service" => AbantoVerb::Service,
        b"device" => AbantoVerb::Device,
        b"diag" => AbantoVerb::Diag,
        b"power" => AbantoVerb::Power,
        b"store" => AbantoVerb::Store,
        b"recover" => AbantoVerb::Recover,
        b"ls" => AbantoVerb::StoreList,
        b"mkdir" => AbantoVerb::StoreMakeCatalog,
        b"write" => AbantoVerb::StoreWrite,
        b"cat" => AbantoVerb::StoreRead,
        b"rm" => AbantoVerb::StoreRemove,
        b"snap" => AbantoVerb::StoreSnapshot,
        b"db" => AbantoVerb::StoreDatabase,
        b"apm" => AbantoVerb::PackageHotSwap,
        _ => return Err(CliError::UnknownVerb),
    };

    let allowed = match verb {
        AbantoVerb::Status
        | AbantoVerb::Store
        | AbantoVerb::StoreList
        | AbantoVerb::StoreRead
        | AbantoVerb::StoreDatabase => true,
        AbantoVerb::StoreMakeCatalog
        | AbantoVerb::StoreWrite
        | AbantoVerb::StoreRemove
        | AbantoVerb::StoreSnapshot => matches!(
            mode,
            CliMode::Normal | CliMode::Administrative | CliMode::Recovery | CliMode::Remote
        ),
        AbantoVerb::Diag => matches!(
            mode,
            CliMode::Administrative | CliMode::Recovery | CliMode::Debug | CliMode::Remote
        ),
        AbantoVerb::Domain | AbantoVerb::Service | AbantoVerb::Device => matches!(
            mode,
            CliMode::Administrative | CliMode::Recovery | CliMode::Remote
        ),
        AbantoVerb::Power | AbantoVerb::Recover | AbantoVerb::PackageHotSwap => {
            matches!(mode, CliMode::Administrative | CliMode::Recovery)
        }
    };

    if !allowed {
        return Err(CliError::ModeDenied);
    }
    Ok(ParsedCommand { verb, target: rest })
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while let Some((first, tail)) = bytes.split_first() {
        if matches!(*first, b' ' | b'\t' | b'\r' | b'\n') {
            bytes = tail;
        } else {
            break;
        }
    }
    while let Some((last, head)) = bytes.split_last() {
        if matches!(*last, b' ' | b'\t' | b'\r' | b'\n') {
            bytes = head;
        } else {
            break;
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_original_grammar_and_enforces_cli_mode_gate() {
        let cmd = parse_command(b"  service storage  ", CliMode::Administrative).expect("ok");
        assert_eq!(cmd.verb, AbantoVerb::Service);
        assert_eq!(cmd.target, b"storage");

        for (line, expected) in [
            (&b"ls abanto://"[..], AbantoVerb::StoreList),
            (&b"mkdir abanto://docs"[..], AbantoVerb::StoreMakeCatalog),
            (&b"write abanto://a.txt"[..], AbantoVerb::StoreWrite),
            (&b"cat usb0://info"[..], AbantoVerb::StoreRead),
            (&b"rm abanto://old"[..], AbantoVerb::StoreRemove),
            (&b"snap root"[..], AbantoVerb::StoreSnapshot),
            (&b"db status"[..], AbantoVerb::StoreDatabase),
            (&b"apm swap aos8"[..], AbantoVerb::PackageHotSwap),
        ] {
            let parsed = parse_command(line, CliMode::Administrative).expect("aos8 cli ok");
            assert_eq!(parsed.verb, expected);
        }

        assert_eq!(
            parse_command(b"power reboot", CliMode::Normal),
            Err(CliError::ModeDenied)
        );
        assert_eq!(
            parse_command(b"apm swap gui", CliMode::Normal),
            Err(CliError::ModeDenied)
        );
        assert_eq!(
            parse_command(b"recover verify", CliMode::Recovery),
            Ok(ParsedCommand {
                verb: AbantoVerb::Recover,
                target: b"verify",
            })
        );
        assert_eq!(
            parse_command(b"unknown_cmd", CliMode::Debug),
            Err(CliError::UnknownVerb)
        );
    }
}
