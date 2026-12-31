// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-os (`abanto-os.aos` · AOS8 · Ring-3)
// Environment: #![no_std], zero unsafe, zero alloc

//! Live interactive Ring-3 `ABANTO-CLI` (`abanto-os>`) console engine.
//!
//! Executes strictly inside `abanto-os.aos` (Ring-3) over the zero-copy
//! lock-free SPSC [`AbantoConsoleMailbox`] (`input_ring` / `tx_ring`).
//! Zero CLI command parsing or driver code ever enters Ring-0 `abanto-kernel.akb`.

use abanto_ipc_protocol::{AbantoConsoleMailbox, AbantoEndpointId};
use abanto_os_api::{AbantoVfsNodeKind, ABANTO_AFS_SUPER_MAGIC};

use crate::afs::{AfsStore, AfsVolumeHeader, AFS_ACCESS_READ, AFS_ACCESS_WRITE};
use crate::apm::{ApmHotSwapManager, HotSwapPhase, ABANTOFS_APM_SLOT_ID};
use crate::fs_client::{FsClient, FsScheme};

/// Maximum static line length accepted by the interactive `abanto-os>` prompt.
pub const CONSOLE_LINE_MAX: usize = 128;

/// Static Ring-3 TX drain queue backing streaming output over the 256-byte SPSC ring.
pub const CONSOLE_TX_PENDING_MAX: usize = 1024;

/// Maximum catalog/stream entries tracked inside the static zero-heap AFS console namespace.
pub const MAX_CONSOLE_ENTRIES: usize = 24;

/// Maximum inline byte length per static console name.
pub const MAX_ENTRY_NAME: usize = 32;

/// Maximum inline byte length per static console data stream.
pub const MAX_ENTRY_DATA: usize = 96;

/// Prompt emitted after every completed command.
pub const CONSOLE_PROMPT: &[u8] = b"abanto-os> ";

/// Well-known `apm` slot identifiers exposed in `apm list`.
const APM_SLOT_KERNEL: u32 = 0x0001;
const APM_SLOT_OS: u32 = 0x0002;
const APM_SLOT_GUI: u32 = 0x0003;

#[derive(Clone, Copy)]
struct ConsoleEntry {
    occupied: bool,
    is_dir: bool,
    node_id: u64,
    name: [u8; MAX_ENTRY_NAME],
    name_len: u8,
    data: [u8; MAX_ENTRY_DATA],
    data_len: u8,
}

impl ConsoleEntry {
    const fn empty() -> Self {
        Self {
            occupied: false,
            is_dir: false,
            node_id: 0,
            name: [0u8; MAX_ENTRY_NAME],
            name_len: 0,
            data: [0u8; MAX_ENTRY_DATA],
            data_len: 0,
        }
    }

    fn name_bytes(&self) -> &[u8] {
        &self.name[..self.name_len as usize]
    }

    fn data_bytes(&self) -> &[u8] {
        &self.data[..self.data_len as usize]
    }
}

/// Zero-heap, zero-unsafe Ring-3 interactive console state hosted inside `abanto-os.aos`.
pub struct Ring3OsConsole {
    initialized: bool,
    last_was_cr: bool,
    tick_ns: u64,
    line_buf: [u8; CONSOLE_LINE_MAX],
    line_len: usize,
    tx_pending: [u8; CONSOLE_TX_PENDING_MAX],
    tx_pos: usize,
    tx_len: usize,
    afs: Option<AfsStore>,
    fs_client: FsClient,
    apm: ApmHotSwapManager,
    entries: [ConsoleEntry; MAX_CONSOLE_ENTRIES],
}

impl Default for Ring3OsConsole {
    fn default() -> Self {
        Self::new()
    }
}

impl Ring3OsConsole {
    /// Creates an uninitialized statically allocated console instance (zero heap).
    pub const fn new() -> Self {
        Self {
            initialized: false,
            last_was_cr: false,
            tick_ns: 1,
            line_buf: [0u8; CONSOLE_LINE_MAX],
            line_len: 0,
            tx_pending: [0u8; CONSOLE_TX_PENDING_MAX],
            tx_pos: 0,
            tx_len: 0,
            afs: None,
            fs_client: FsClient::new(),
            apm: ApmHotSwapManager::new(),
            entries: [ConsoleEntry::empty(); MAX_CONSOLE_ENTRIES],
        }
    }

    /// Drives one non-blocking poll cycle over `mailbox`'s zero-copy SPSC byte rings.
    ///
    /// Returns `1` when the mailbox is valid and active, or `0` on contract mismatch.
    pub fn poll(&mut self, mailbox: &mut AbantoConsoleMailbox) -> u32 {
        if !mailbox.validate() {
            return 0;
        }
        if !self.initialized {
            self.init_state(mailbox);
            self.initialized = true;
        }

        // 1. Always drain queued TX bytes into the lock-free SPSC ring first.
        self.flush_tx(mailbox);
        if self.tx_pos < self.tx_len {
            return 1;
        }

        // 2. Drain RX bytes pushed by Ring-0 hardware UART polling into `input_ring`.
        while let Some(b) = mailbox.input_ring.try_pop_byte() {
            if b == b'\r' {
                self.last_was_cr = true;
                self.queue_bytes(b"\r\n");
                self.execute_buffered_line(mailbox);
                self.flush_tx(mailbox);
                if self.tx_pos < self.tx_len {
                    break;
                }
                continue;
            }
            if b == b'\n' {
                if self.last_was_cr {
                    self.last_was_cr = false;
                    continue;
                }
                self.queue_bytes(b"\r\n");
                self.execute_buffered_line(mailbox);
                self.flush_tx(mailbox);
                if self.tx_pos < self.tx_len {
                    break;
                }
                continue;
            }
            self.last_was_cr = false;

            if b == 0x08 || b == 0x7F {
                if self.line_len > 0 {
                    self.line_len -= 1;
                    self.queue_bytes(b"\x08 \x08");
                }
                continue;
            }
            if (0x20..=0x7E).contains(&b) && self.line_len < CONSOLE_LINE_MAX - 1 {
                self.line_buf[self.line_len] = b;
                self.line_len += 1;
                self.queue_byte(b);
            }
        }

        self.flush_tx(mailbox);
        1
    }

    fn init_state(&mut self, mailbox: &AbantoConsoleMailbox) {
        self.fs_client
            .bind_volume(FsScheme::AbantoRoot, AbantoEndpointId(11));
        self.fs_client
            .bind_volume(FsScheme::Usb0, AbantoEndpointId(12));

        let hdr = AfsVolumeHeader {
            magic: ABANTO_AFS_SUPER_MAGIC,
            committed_gen: 1,
            root_catalog_id: 1,
        };
        self.afs = AfsStore::format(hdr, 1).ok();

        let _ = self.seed_entry(true, b"sys", b"");
        let _ = self.seed_entry(true, b"docs", b"");
        let _ = self.seed_entry(
            false,
            b"README.TXT",
            b"ABANTO-OS v9.0 Ring-3 zero-copy AFS store",
        );

        let _ = self.apm.register_slot(APM_SLOT_KERNEL, 9);
        let _ = self.apm.register_slot(APM_SLOT_OS, 9);
        let _ = self.apm.register_slot(APM_SLOT_GUI, 9);
        let _ = self.apm.register_slot(ABANTOFS_APM_SLOT_ID, 25);

        self.queue_bytes(b"\r\n[ABANTO-OS] Ring-3 interactive console ready (arch=");
        self.queue_bytes(arch_name(mailbox.arch_id));
        self.queue_bytes(b", zero-copy=FLAG_BORROWED, heap=0B)\r\n");
        self.queue_bytes(b"Type 'help' for available commands.\r\n");
        self.queue_bytes(CONSOLE_PROMPT);
    }

    fn seed_entry(&mut self, is_dir: bool, name: &[u8], data: &[u8]) -> bool {
        let Some(idx) = self.find_free_slot() else {
            return false;
        };
        let node_id = self.alloc_afs_node(is_dir, data.len() as u64);
        self.entries[idx] = make_entry(node_id, is_dir, name, data);
        true
    }

    fn alloc_afs_node(&mut self, is_dir: bool, size: u64) -> u64 {
        self.tick_ns = self.tick_ns.saturating_add(1);
        let kind = if is_dir {
            AbantoVfsNodeKind::Catalog
        } else {
            AbantoVfsNodeKind::DataStream
        };
        if let Some(ref mut afs) = self.afs {
            afs.create_node(kind, AFS_ACCESS_READ | AFS_ACCESS_WRITE, size, self.tick_ns)
                .unwrap_or(0)
        } else {
            0
        }
    }

    fn execute_buffered_line(&mut self, mailbox: &mut AbantoConsoleMailbox) {
        let len = self.line_len;
        self.line_len = 0;

        // Snapshot into a tiny local buffer so command handlers can borrow `self` cleanly.
        let mut cmd_buf = [0u8; CONSOLE_LINE_MAX];
        let mut i = 0usize;
        while i < len {
            cmd_buf[i] = self.line_buf[i];
            i += 1;
        }
        let line = trim_ascii(&cmd_buf[..len]);
        if !line.is_empty() {
            mailbox.rx_commands_handled = mailbox.rx_commands_handled.saturating_add(1);
            let (verb, rest) = split_first_word(line);
            self.dispatch_command(verb, rest, mailbox);
        }
        self.queue_bytes(CONSOLE_PROMPT);
    }

    fn dispatch_command(&mut self, verb: &[u8], args: &[u8], mailbox: &AbantoConsoleMailbox) {
        match verb {
            b"help" => {
                self.queue_bytes(b"ABANTO-CLI (Ring-3 abanto-os.aos):\r\n");
                self.queue_bytes(b"  help                   Show this command summary\r\n");
                self.queue_bytes(b"  ls [abanto://]         List AFS catalog entries\r\n");
                self.queue_bytes(b"  mkdir <name>           Create AFS catalog directory\r\n");
                self.queue_bytes(b"  write <name> <text>    Write bytes to AFS data stream\r\n");
                self.queue_bytes(b"  cat <name>             Read bytes from AFS data stream\r\n");
                self.queue_bytes(b"  apm list               Show live apm package slots\r\n");
                self.queue_bytes(b"  sysinfo                Show arch, ASIDs & zero-copy stats\r\n");
                self.queue_bytes(b"  status                 Short system status line\r\n");
                self.queue_bytes(b"  clear                  Clear terminal screen\r\n");
            }
            b"ls" => self.cmd_ls(args),
            b"mkdir" => self.cmd_mkdir(args),
            b"write" => self.cmd_write(args),
            b"cat" => self.cmd_cat(args),
            b"apm" => self.cmd_apm(args),
            b"sysinfo" => self.cmd_sysinfo(mailbox),
            b"status" => {
                self.queue_bytes(b"OK arch=");
                self.queue_bytes(arch_name(mailbox.arch_id));
                self.queue_bytes(b" ring=3 afs_gen=");
                let gen = self.afs.map_or(0, |a| a.committed_gen());
                self.queue_u64_dec(gen);
                self.queue_bytes(b" cmds=");
                self.queue_u64_dec(mailbox.rx_commands_handled);
                self.queue_bytes(b"\r\n");
            }
            b"clear" => {
                self.queue_bytes(b"\x1b[2J\x1b[H");
            }
            _ => {
                self.queue_bytes(b"ERR unknown verb: ");
                self.queue_bytes(verb);
                self.queue_bytes(b" (try 'help')\r\n");
            }
        }
    }

    fn normalize_target<'a>(&mut self, raw: &'a [u8]) -> Option<&'a [u8]> {
        let trimmed = trim_ascii(raw);
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.starts_with(b"abanto://") || trimmed.starts_with(b"usb0://") {
            let (parsed, _) = self.fs_client.resolve(trimmed).ok()?;
            if parsed.relative_path.is_empty() {
                None
            } else {
                Some(parsed.relative_path)
            }
        } else {
            let mut i = 0usize;
            while i < trimmed.len() {
                if trimmed[i] == 0 {
                    return None;
                }
                if i + 1 < trimmed.len() && trimmed[i] == b'.' && trimmed[i + 1] == b'.' {
                    return None;
                }
                i += 1;
            }
            Some(trimmed)
        }
    }

    fn cmd_ls(&mut self, args: &[u8]) {
        let trimmed = trim_ascii(args);
        if !trimmed.is_empty()
            && (trimmed.starts_with(b"abanto://") || trimmed.starts_with(b"usb0://"))
            && self.fs_client.resolve(trimmed).is_err()
        {
            self.queue_bytes(b"ERR invalid URI\r\n");
            return;
        }
        self.queue_bytes(b"abanto:// (afs_gen=");
        let gen = self.afs.map_or(0, |a| a.committed_gen());
        self.queue_u64_dec(gen);
        self.queue_bytes(b")\r\n");

        let mut count = 0u64;
        let mut i = 0usize;
        while i < MAX_CONSOLE_ENTRIES {
            let entry = self.entries[i];
            if entry.occupied {
                if entry.is_dir {
                    self.queue_bytes(b"  [DIR ] ");
                } else {
                    self.queue_bytes(b"  [FILE] ");
                }
                self.queue_bytes(entry.name_bytes());
                if !entry.is_dir {
                    self.queue_bytes(b" (");
                    self.queue_u64_dec(entry.data_len as u64);
                    self.queue_bytes(b" B)");
                }
                self.queue_bytes(b"\r\n");
                count += 1;
            }
            i += 1;
        }
        self.queue_u64_dec(count);
        self.queue_bytes(b" entry(ies)\r\n");
    }

    fn cmd_mkdir(&mut self, args: &[u8]) {
        let Some(name) = self.normalize_target(args) else {
            self.queue_bytes(b"ERR usage: mkdir <name|abanto://name>\r\n");
            return;
        };
        if name.len() > MAX_ENTRY_NAME {
            self.queue_bytes(b"ERR name too long (max 32 B)\r\n");
            return;
        }
        if self.find_entry_idx(name).is_some() {
            self.queue_bytes(b"ERR already exists: ");
            self.queue_bytes(name);
            self.queue_bytes(b"\r\n");
            return;
        }
        let Some(idx) = self.find_free_slot() else {
            self.queue_bytes(b"ERR catalog table full\r\n");
            return;
        };
        let node_id = self.alloc_afs_node(true, 0);
        self.entries[idx] = make_entry(node_id, true, name, b"");
        self.queue_bytes(b"OK mkdir abanto://");
        self.queue_bytes(name);
        self.queue_bytes(b" (node=");
        self.queue_u64_dec(node_id);
        self.queue_bytes(b")\r\n");
    }

    fn cmd_write(&mut self, args: &[u8]) {
        let (raw_name, raw_data) = split_first_word(args);
        let Some(name) = self.normalize_target(raw_name) else {
            self.queue_bytes(b"ERR usage: write <name|abanto://name> <text>\r\n");
            return;
        };
        if name.len() > MAX_ENTRY_NAME {
            self.queue_bytes(b"ERR name too long (max 32 B)\r\n");
            return;
        }
        let data = if raw_data.len() > MAX_ENTRY_DATA {
            &raw_data[..MAX_ENTRY_DATA]
        } else {
            raw_data
        };

        if let Some(idx) = self.find_entry_idx(name) {
            if self.entries[idx].is_dir {
                self.queue_bytes(b"ERR target is a directory\r\n");
                return;
            }
            let node_id = self.entries[idx].node_id;
            write_bytes_to_fixed(&mut self.entries[idx].data, data);
            self.entries[idx].data_len = data.len() as u8;
            self.tick_ns = self.tick_ns.saturating_add(1);
            let gen = if let Some(ref mut afs) = self.afs {
                afs.commit_size(node_id, data.len() as u64, self.tick_ns)
                    .unwrap_or(0)
            } else {
                0
            };
            self.queue_bytes(b"OK write ");
            self.queue_u64_dec(data.len() as u64);
            self.queue_bytes(b" B (gen=");
            self.queue_u64_dec(gen);
            self.queue_bytes(b")\r\n");
            return;
        }

        let Some(idx) = self.find_free_slot() else {
            self.queue_bytes(b"ERR catalog table full\r\n");
            return;
        };
        let node_id = self.alloc_afs_node(false, data.len() as u64);
        self.entries[idx] = make_entry(node_id, false, name, data);
        self.queue_bytes(b"OK write abanto://");
        self.queue_bytes(name);
        self.queue_bytes(b" ");
        self.queue_u64_dec(data.len() as u64);
        self.queue_bytes(b" B\r\n");
    }

    fn cmd_cat(&mut self, args: &[u8]) {
        let Some(name) = self.normalize_target(args) else {
            self.queue_bytes(b"ERR usage: cat <name|abanto://name>\r\n");
            return;
        };
        let Some(idx) = self.find_entry_idx(name) else {
            self.queue_bytes(b"ERR not found: ");
            self.queue_bytes(name);
            self.queue_bytes(b"\r\n");
            return;
        };
        let entry = self.entries[idx];
        if entry.is_dir {
            self.queue_bytes(b"ERR target is a directory\r\n");
            return;
        }
        self.queue_bytes(entry.data_bytes());
        self.queue_bytes(b"\r\n");
    }

    fn cmd_apm(&mut self, args: &[u8]) {
        let sub = trim_ascii(args);
        if !sub.is_empty() && sub != b"list" {
            self.queue_bytes(b"ERR usage: apm list\r\n");
            return;
        }
        self.queue_bytes(b"APM live slots:\r\n");
        let slots: [(u32, &[u8]); 4] = [
            (APM_SLOT_KERNEL, b"abanto-kernel.akb"),
            (APM_SLOT_OS, b"abanto-os.aos"),
            (APM_SLOT_GUI, b"asutra-gui.aui"),
            (ABANTOFS_APM_SLOT_ID, b"abantofs.adm"),
        ];
        let mut i = 0usize;
        while i < slots.len() {
            let (slot_id, label) = slots[i];
            if let Some(slot) = self.apm.get(slot_id) {
                self.queue_bytes(b"  ");
                self.queue_bytes(label);
                self.queue_bytes(b"  gen=");
                self.queue_u64_dec(slot.active_gen);
                self.queue_bytes(b"  fallback=");
                self.queue_u64_dec(slot.fallback_gen);
                self.queue_bytes(b"  state=");
                self.queue_bytes(phase_name(slot.phase));
                self.queue_bytes(b"\r\n");
            }
            i += 1;
        }
    }

    fn cmd_sysinfo(&mut self, mailbox: &AbantoConsoleMailbox) {
        self.queue_bytes(b"ABANTO-KERNEL v9.0 (Pure Hybrid, #![no_std], Zero-Heap)\r\n");
        self.queue_bytes(b"  arch:      ");
        self.queue_bytes(arch_name(mailbox.arch_id));
        self.queue_bytes(b"\r\n  root_phys: ");
        self.queue_u64_hex(mailbox.root_phys);
        self.queue_bytes(b"\r\n  asids:     aos=");
        self.queue_u64_dec(mailbox.aos_asid as u64);
        self.queue_bytes(b" aui=");
        self.queue_u64_dec(mailbox.aui_asid as u64);
        self.queue_bytes(b" aep=");
        self.queue_u64_dec(mailbox.aep_asid as u64);
        self.queue_bytes(b"\r\n  zero_copy: FLAG_BORROWED=");
        if mailbox.granted_window.is_borrowed() {
            self.queue_bytes(b"true");
        } else {
            self.queue_bytes(b"false");
        }
        self.queue_bytes(b" rx_kicks=");
        self.queue_u64_dec(mailbox.input_ring.doorbell_kicks());
        self.queue_bytes(b" tx_kicks=");
        self.queue_u64_dec(mailbox.tx_ring.doorbell_kicks());
        self.queue_bytes(b"\r\n  afs_gen:   ");
        let gen = self.afs.map_or(0, |a| a.committed_gen());
        self.queue_u64_dec(gen);
        self.queue_bytes(b"  heap: 0B (static pre-allocated)\r\n");
        self.queue_bytes(b"  commands:  ");
        self.queue_u64_dec(mailbox.rx_commands_handled);
        self.queue_bytes(b"\r\n");
    }

    fn find_free_slot(&self) -> Option<usize> {
        let mut i = 0usize;
        while i < MAX_CONSOLE_ENTRIES {
            if !self.entries[i].occupied {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    fn find_entry_idx(&self, name: &[u8]) -> Option<usize> {
        let mut i = 0usize;
        while i < MAX_CONSOLE_ENTRIES {
            if self.entries[i].occupied && self.entries[i].name_bytes() == name {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    fn queue_byte(&mut self, b: u8) {
        if self.tx_len < CONSOLE_TX_PENDING_MAX {
            self.tx_pending[self.tx_len] = b;
            self.tx_len += 1;
        }
    }

    fn queue_bytes(&mut self, bytes: &[u8]) {
        let mut i = 0usize;
        while i < bytes.len() && self.tx_len < CONSOLE_TX_PENDING_MAX {
            self.tx_pending[self.tx_len] = bytes[i];
            self.tx_len += 1;
            i += 1;
        }
    }

    fn queue_u64_dec(&mut self, mut n: u64) {
        let mut buf = [0u8; 20];
        if n == 0 {
            self.queue_byte(b'0');
            return;
        }
        let mut idx = 0usize;
        while n > 0 {
            buf[idx] = b'0' + (n % 10) as u8;
            n /= 10;
            idx += 1;
        }
        while idx > 0 {
            idx -= 1;
            self.queue_byte(buf[idx]);
        }
    }

    fn queue_u64_hex(&mut self, n: u64) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        self.queue_bytes(b"0x");
        let mut started = false;
        let mut shift = 60i32;
        while shift >= 0 {
            let nibble = ((n >> shift) & 0xF) as usize;
            if nibble != 0 || started || shift == 0 {
                started = true;
                self.queue_byte(HEX[nibble]);
            }
            shift -= 4;
        }
    }

    fn flush_tx(&mut self, mailbox: &AbantoConsoleMailbox) {
        while self.tx_pos < self.tx_len {
            let b = self.tx_pending[self.tx_pos];
            if !mailbox.tx_ring.try_push_byte(b) {
                break;
            }
            self.tx_pos += 1;
        }
        if self.tx_pos >= self.tx_len {
            self.tx_pos = 0;
            self.tx_len = 0;
        }
    }
}

fn make_entry(node_id: u64, is_dir: bool, name: &[u8], data: &[u8]) -> ConsoleEntry {
    let mut entry = ConsoleEntry::empty();
    entry.occupied = true;
    entry.is_dir = is_dir;
    entry.node_id = node_id;
    let nlen = if name.len() > MAX_ENTRY_NAME {
        MAX_ENTRY_NAME
    } else {
        name.len()
    };
    write_bytes_to_fixed(&mut entry.name, &name[..nlen]);
    entry.name_len = nlen as u8;
    let dlen = if data.len() > MAX_ENTRY_DATA {
        MAX_ENTRY_DATA
    } else {
        data.len()
    };
    write_bytes_to_fixed(&mut entry.data, &data[..dlen]);
    entry.data_len = dlen as u8;
    entry
}

fn write_bytes_to_fixed(dst: &mut [u8], src: &[u8]) {
    let mut i = 0usize;
    while i < dst.len() {
        dst[i] = if i < src.len() { src[i] } else { 0 };
        i += 1;
    }
}

fn arch_name(arch_id: u16) -> &'static [u8] {
    match arch_id {
        1 => b"x86_64",
        2 => b"aarch64",
        3 => b"riscv64",
        _ => b"unknown",
    }
}

fn phase_name(phase: HotSwapPhase) -> &'static [u8] {
    match phase {
        HotSwapPhase::Stable => b"Stable",
        HotSwapPhase::Staged => b"Staged",
        HotSwapPhase::SwitchedPendingVerify => b"Pending",
        HotSwapPhase::RolledBack => b"RolledBack",
    }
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

fn split_first_word(bytes: &[u8]) -> (&[u8], &[u8]) {
    let trimmed = trim_ascii(bytes);
    let mut i = 0usize;
    while i < trimmed.len() {
        if trimmed[i] == b' ' || trimmed[i] == b'\t' {
            return (&trimmed[..i], trim_ascii(&trimmed[i..]));
        }
        i += 1;
    }
    (trimmed, b"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_ipc_protocol::{
        AbantoSharedWindow, ABANTO_SHMEM_FLAG_READ, ABANTO_SHMEM_FLAG_WRITE, FLAG_BORROWED,
    };

    fn test_mailbox() -> AbantoConsoleMailbox {
        let win = AbantoSharedWindow {
            region_handle: 7,
            byte_len: 4096,
            offset: 0,
            access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE | FLAG_BORROWED,
            reserved: 0,
        };
        AbantoConsoleMailbox::new(1, 0x0010_2000, 1, 2, 3, 1, win)
    }

    fn pump_command(console: &mut Ring3OsConsole, mb: &mut AbantoConsoleMailbox, cmd: &[u8]) -> [u8; 1024] {
        let mut out = [0u8; 1024];
        let mut out_len = 0usize;
        let mut pushed = 0usize;
        for _ in 0..64 {
            while pushed < cmd.len() && mb.input_ring.try_push_byte(cmd[pushed]) {
                pushed += 1;
            }
            assert_eq!(console.poll(mb), 1);
            while let Some(b) = mb.tx_ring.try_pop_byte() {
                if out_len < out.len() {
                    out[out_len] = b;
                    out_len += 1;
                }
            }
            if pushed == cmd.len() && mb.input_ring.is_empty() && mb.tx_ring.is_empty() && console.tx_pos == console.tx_len {
                break;
            }
        }
        out
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        if needle.is_empty() {
            return true;
        }
        let mut i = 0usize;
        while i + needle.len() <= haystack.len() {
            if &haystack[i..i + needle.len()] == needle {
                return true;
            }
            i += 1;
        }
        false
    }

    #[test]
    fn executes_interactive_commands_over_zero_copy_spsc_mailbox() {
        let mut console = Ring3OsConsole::new();
        let mut mb = test_mailbox();

        let banner = pump_command(&mut console, &mut mb, b"");
        assert!(contains(&banner, b"abanto-os> "));

        let help = pump_command(&mut console, &mut mb, b"help\r\n");
        assert!(contains(&help, b"mkdir"));
        assert!(contains(&help, b"apm list"));

        let mk = pump_command(&mut console, &mut mb, b"mkdir abanto://notes\r");
        assert!(contains(&mk, b"OK mkdir abanto://notes"));

        let wr = pump_command(&mut console, &mut mb, b"write abanto://hi.txt hello-v9\n");
        assert!(contains(&wr, b"OK write abanto://hi.txt"));

        let rd = pump_command(&mut console, &mut mb, b"cat abanto://hi.txt\r");
        assert!(contains(&rd, b"hello-v9"));

        let ls = pump_command(&mut console, &mut mb, b"ls\r");
        assert!(contains(&ls, b"notes"));
        assert!(contains(&ls, b"hi.txt"));

        let apm = pump_command(&mut console, &mut mb, b"apm list\r");
        assert!(contains(&apm, b"abantofs.adm"));
        assert!(contains(&apm, b"abanto-os.aos"));

        let info = pump_command(&mut console, &mut mb, b"sysinfo\r");
        assert!(contains(&info, b"FLAG_BORROWED=true"));
        assert!(contains(&info, b"heap: 0B"));

        // Verify backspace editing works cleanly.
        let bs = pump_command(&mut console, &mut mb, b"lss\x7f\r");
        assert!(contains(&bs, b"entry(ies)"));
    }
}
