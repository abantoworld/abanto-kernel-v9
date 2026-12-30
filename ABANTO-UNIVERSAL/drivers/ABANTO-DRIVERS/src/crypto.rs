// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abantofs.adm`, `abantofs_v25.adm` · ADM8 · Ring-3)
// Environment: #![no_std], zero unsafe, zero alloc

//! Zero-heap pure-Rust cryptographic primitives for **`AFS-ULTIMA`**:
//! - **RFC 8439 ChaCha20** stream cipher (20 rounds, 96-bit nonce, 32-bit counter)
//! - **RFC 8439 Poly1305** one-time authenticator (5-limb 26-bit radix `2^130 - 5`)
//! - **RFC 8439 ChaCha20-Poly1305** AEAD (streaming zero-heap encrypt/decrypt + constant-time tag verify)
//! - **FIPS 202 SHA3-256** (`Keccak-f[1600]`, 24 rounds, rate 136 bytes, domain pad `0x06`)
//! - **Content-addressed `SHA3-256` Merkle tree** (domain-separated leaf/internal hashing, bounded stack proofs)
//!
//! All state resides strictly in fixed-size stack arrays; zero heap allocation occurs anywhere.

use crate::afs_ultima::{AEAD_NONCE_BYTES, AEAD_TAG_BYTES, MAX_MERKLE_DEPTH, SHA3_256_BYTES, Sha3MerkleProof};

/// Key length in bytes for `ChaCha20-Poly1305` (256-bit).
pub const AEAD_KEY_BYTES: usize = 32;

/// Maximum leaf count supported by the zero-heap stack Merkle root helper.
pub const MAX_MERKLE_LEAVES: usize = 64;

/// Errors emitted by `AFS-ULTIMA` cryptographic verification paths.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoError {
    /// Poly1305 authentication tag did not match computed MAC.
    AuthenticationFailed = 1,
    /// Merkle proof exceeded `MAX_MERKLE_DEPTH`.
    MerkleDepthExceeded = 2,
    /// Merkle leaf count exceeded `MAX_MERKLE_LEAVES` or was empty.
    InvalidLeafCount = 3,
    /// Requested leaf index fell outside the provided leaf slice.
    LeafIndexOutOfBounds = 4,
}

/// Constant-time 16-byte equality comparison for Poly1305 authentication tags.
#[inline]
pub fn ct_eq_16(a: &[u8; AEAD_TAG_BYTES], b: &[u8; AEAD_TAG_BYTES]) -> bool {
    let mut diff: u8 = 0;
    let mut i = 0usize;
    while i < AEAD_TAG_BYTES {
        diff |= a[i] ^ b[i];
        i += 1;
    }
    diff == 0
}

#[inline]
const fn read_le_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[inline]
const fn read_le_u64(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ])
}

// ============================================================================
// RFC 8439 ChaCha20
// ============================================================================

/// Executes one RFC 8439 §2.1 ChaCha20 quarter round on `state[a, b, c, d]`.
#[inline]
pub fn chacha20_quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    state[a] = state[a].wrapping_add(state[b]);
    state[d] ^= state[a];
    state[d] = state[d].rotate_left(16);

    state[c] = state[c].wrapping_add(state[d]);
    state[b] ^= state[c];
    state[b] = state[b].rotate_left(12);

    state[a] = state[a].wrapping_add(state[b]);
    state[d] ^= state[a];
    state[d] = state[d].rotate_left(8);

    state[c] = state[c].wrapping_add(state[d]);
    state[b] ^= state[c];
    state[b] = state[b].rotate_left(7);
}

/// Produces one 64-byte RFC 8439 §2.3 ChaCha20 keystream block.
pub fn chacha20_block(
    key: &[u8; AEAD_KEY_BYTES],
    counter: u32,
    nonce: &[u8; AEAD_NONCE_BYTES],
) -> [u8; 64] {
    let initial: [u32; 16] = [
        0x6170_7865,
        0x3320_646E,
        0x7962_2D32,
        0x6B20_6574,
        read_le_u32(key, 0),
        read_le_u32(key, 4),
        read_le_u32(key, 8),
        read_le_u32(key, 12),
        read_le_u32(key, 16),
        read_le_u32(key, 20),
        read_le_u32(key, 24),
        read_le_u32(key, 28),
        counter,
        read_le_u32(nonce, 0),
        read_le_u32(nonce, 4),
        read_le_u32(nonce, 8),
    ];

    let mut working = initial;
    let mut round = 0usize;
    while round < 10 {
        // Column rounds
        chacha20_quarter_round(&mut working, 0, 4, 8, 12);
        chacha20_quarter_round(&mut working, 1, 5, 9, 13);
        chacha20_quarter_round(&mut working, 2, 6, 10, 14);
        chacha20_quarter_round(&mut working, 3, 7, 11, 15);
        // Diagonal rounds
        chacha20_quarter_round(&mut working, 0, 5, 10, 15);
        chacha20_quarter_round(&mut working, 1, 6, 11, 12);
        chacha20_quarter_round(&mut working, 2, 7, 8, 13);
        chacha20_quarter_round(&mut working, 3, 4, 9, 14);
        round += 1;
    }

    let mut out = [0u8; 64];
    let mut i = 0usize;
    while i < 16 {
        let word = working[i].wrapping_add(initial[i]).to_le_bytes();
        out[i * 4] = word[0];
        out[i * 4 + 1] = word[1];
        out[i * 4 + 2] = word[2];
        out[i * 4 + 3] = word[3];
        i += 1;
    }
    out
}

/// Applies the RFC 8439 ChaCha20 keystream to `buf` in place starting at `initial_counter`.
pub fn chacha20_xor_in_place(
    key: &[u8; AEAD_KEY_BYTES],
    initial_counter: u32,
    nonce: &[u8; AEAD_NONCE_BYTES],
    buf: &mut [u8],
) {
    let mut counter = initial_counter;
    let mut offset = 0usize;
    while offset < buf.len() {
        let block = chacha20_block(key, counter, nonce);
        counter = counter.wrapping_add(1);
        let remaining = buf.len() - offset;
        let take = if remaining < 64 { remaining } else { 64 };
        let mut i = 0usize;
        while i < take {
            buf[offset + i] ^= block[i];
            i += 1;
        }
        offset += take;
    }
}

// ============================================================================
// RFC 8439 Poly1305 (5-limb 26-bit radix 2^130 - 5)
// ============================================================================

/// Streaming zero-heap RFC 8439 §2.5 Poly1305 authenticator.
#[derive(Clone, Copy, Debug)]
pub struct Poly1305 {
    r: [u64; 5],
    s: [u64; 4],
    pad: [u32; 4],
    h: [u64; 5],
    leftover: [u8; 16],
    leftover_len: usize,
}

impl Poly1305 {
    /// Initializes a Poly1305 state from a 32-byte one-time key `(r || s)`.
    pub fn new(key: &[u8; 32]) -> Self {
        let t0 = read_le_u32(key, 0) as u64;
        let t1 = read_le_u32(key, 4) as u64;
        let t2 = read_le_u32(key, 8) as u64;
        let t3 = read_le_u32(key, 12) as u64;

        let r0 = t0 & 0x03FF_FFFF;
        let r1 = ((t0 >> 26) | (t1 << 6)) & 0x03FF_FF03;
        let r2 = ((t1 >> 20) | (t2 << 12)) & 0x03FF_C0FF;
        let r3 = ((t2 >> 14) | (t3 << 18)) & 0x03F0_3FFF;
        let r4 = (t3 >> 8) & 0x000F_FFFF;

        Self {
            r: [r0, r1, r2, r3, r4],
            s: [r1 * 5, r2 * 5, r3 * 5, r4 * 5],
            pad: [
                read_le_u32(key, 16),
                read_le_u32(key, 20),
                read_le_u32(key, 24),
                read_le_u32(key, 28),
            ],
            h: [0; 5],
            leftover: [0u8; 16],
            leftover_len: 0,
        }
    }

    /// Feeds arbitrary bytes into the Poly1305 accumulator with zero allocation.
    pub fn update(&mut self, mut data: &[u8]) {
        if self.leftover_len > 0 {
            let need = 16 - self.leftover_len;
            let take = if data.len() < need { data.len() } else { need };
            let mut i = 0usize;
            while i < take {
                self.leftover[self.leftover_len + i] = data[i];
                i += 1;
            }
            self.leftover_len += take;
            data = &data[take..];
            if self.leftover_len == 16 {
                let block = self.leftover;
                self.compress_block(&block, true);
                self.leftover_len = 0;
            }
        }

        while data.len() >= 16 {
            let mut block = [0u8; 16];
            let mut i = 0usize;
            while i < 16 {
                block[i] = data[i];
                i += 1;
            }
            self.compress_block(&block, true);
            data = &data[16..];
        }

        if !data.is_empty() {
            let mut i = 0usize;
            while i < data.len() {
                self.leftover[i] = data[i];
                i += 1;
            }
            self.leftover_len = data.len();
        }
    }

    /// Appends zero bytes so the stream aligns to a 16-byte RFC 8439 §2.8 boundary.
    pub fn pad16(&mut self, len: usize) {
        let rem = len % 16;
        if rem != 0 {
            let zeros = [0u8; 16];
            self.update(&zeros[..(16 - rem)]);
        }
    }

    fn compress_block(&mut self, block: &[u8; 16], full_block: bool) {
        let hibit: u64 = if full_block { 1 << 24 } else { 0 };
        let u0 = read_le_u32(block, 0) as u64;
        let u1 = read_le_u32(block, 4) as u64;
        let u2 = read_le_u32(block, 8) as u64;
        let u3 = read_le_u32(block, 12) as u64;

        let h0 = self.h[0] + (u0 & 0x03FF_FFFF);
        let h1 = self.h[1] + (((u0 >> 26) | (u1 << 6)) & 0x03FF_FFFF);
        let h2 = self.h[2] + (((u1 >> 20) | (u2 << 12)) & 0x03FF_FFFF);
        let h3 = self.h[3] + (((u2 >> 14) | (u3 << 18)) & 0x03FF_FFFF);
        let h4 = self.h[4] + ((u3 >> 8) | hibit);

        let r0 = self.r[0];
        let r1 = self.r[1];
        let r2 = self.r[2];
        let r3 = self.r[3];
        let r4 = self.r[4];
        let s1 = self.s[0];
        let s2 = self.s[1];
        let s3 = self.s[2];
        let s4 = self.s[3];

        let d0 = h0 * r0 + h1 * s4 + h2 * s3 + h3 * s2 + h4 * s1;
        let mut d1 = h0 * r1 + h1 * r0 + h2 * s4 + h3 * s3 + h4 * s2;
        let mut d2 = h0 * r2 + h1 * r1 + h2 * r0 + h3 * s4 + h4 * s3;
        let mut d3 = h0 * r3 + h1 * r2 + h2 * r1 + h3 * r0 + h4 * s4;
        let mut d4 = h0 * r4 + h1 * r3 + h2 * r2 + h3 * r1 + h4 * r0;

        let mut c = d0 >> 26;
        let mut nh0 = d0 & 0x03FF_FFFF;
        d1 += c;
        c = d1 >> 26;
        let mut nh1 = d1 & 0x03FF_FFFF;
        d2 += c;
        c = d2 >> 26;
        let nh2 = d2 & 0x03FF_FFFF;
        d3 += c;
        c = d3 >> 26;
        let nh3 = d3 & 0x03FF_FFFF;
        d4 += c;
        c = d4 >> 26;
        let nh4 = d4 & 0x03FF_FFFF;

        nh0 += c * 5;
        c = nh0 >> 26;
        nh0 &= 0x03FF_FFFF;
        nh1 += c;

        self.h = [nh0, nh1, nh2, nh3, nh4];
    }

    /// Finalizes and returns the 16-byte Poly1305 authentication tag.
    pub fn finalize(mut self) -> [u8; AEAD_TAG_BYTES] {
        if self.leftover_len > 0 {
            let mut block = [0u8; 16];
            let mut i = 0usize;
            while i < self.leftover_len {
                block[i] = self.leftover[i];
                i += 1;
            }
            block[self.leftover_len] = 1;
            self.compress_block(&block, false);
        }

        let mut h0 = self.h[0];
        let mut h1 = self.h[1];
        let mut h2 = self.h[2];
        let mut h3 = self.h[3];
        let mut h4 = self.h[4];

        let mut c = h1 >> 26;
        h1 &= 0x03FF_FFFF;
        h2 += c;
        c = h2 >> 26;
        h2 &= 0x03FF_FFFF;
        h3 += c;
        c = h3 >> 26;
        h3 &= 0x03FF_FFFF;
        h4 += c;
        c = h4 >> 26;
        h4 &= 0x03FF_FFFF;
        h0 += c * 5;
        c = h0 >> 26;
        h0 &= 0x03FF_FFFF;
        h1 += c;

        // Canonical constant-time reduction modulo 2^130 - 5
        let mut g0 = h0 + 5;
        c = g0 >> 26;
        g0 &= 0x03FF_FFFF;
        let mut g1 = h1 + c;
        c = g1 >> 26;
        g1 &= 0x03FF_FFFF;
        let mut g2 = h2 + c;
        c = g2 >> 26;
        g2 &= 0x03FF_FFFF;
        let mut g3 = h3 + c;
        c = g3 >> 26;
        g3 &= 0x03FF_FFFF;
        let g4 = h4.wrapping_add(c).wrapping_sub(1 << 26);

        let mask = (g4 >> 63).wrapping_sub(1);
        h0 = (g0 & mask) | (h0 & !mask);
        h1 = (g1 & mask) | (h1 & !mask);
        h2 = (g2 & mask) | (h2 & !mask);
        h3 = (g3 & mask) | (h3 & !mask);
        h4 = (g4 & mask) | (h4 & !mask);

        let mut f0 = (h0 | (h1 << 26)) & 0xFFFF_FFFF;
        let mut f1 = ((h1 >> 6) | (h2 << 20)) & 0xFFFF_FFFF;
        let mut f2 = ((h2 >> 12) | (h3 << 14)) & 0xFFFF_FFFF;
        let mut f3 = ((h3 >> 18) | (h4 << 8)) & 0xFFFF_FFFF;

        f0 += self.pad[0] as u64;
        let c0 = f0 >> 32;
        f1 += (self.pad[1] as u64) + c0;
        let c1 = f1 >> 32;
        f2 += (self.pad[2] as u64) + c1;
        let c2 = f2 >> 32;
        f3 += (self.pad[3] as u64) + c2;

        let mut out = [0u8; AEAD_TAG_BYTES];
        let b0 = (f0 as u32).to_le_bytes();
        let b1 = (f1 as u32).to_le_bytes();
        let b2 = (f2 as u32).to_le_bytes();
        let b3 = (f3 as u32).to_le_bytes();
        let mut i = 0usize;
        while i < 4 {
            out[i] = b0[i];
            out[4 + i] = b1[i];
            out[8 + i] = b2[i];
            out[12 + i] = b3[i];
            i += 1;
        }
        out
    }
}

/// Computes the one-shot RFC 8439 Poly1305 tag over `msg`.
pub fn poly1305_mac(key: &[u8; 32], msg: &[u8]) -> [u8; AEAD_TAG_BYTES] {
    let mut mac = Poly1305::new(key);
    mac.update(msg);
    mac.finalize()
}

fn poly1305_aead_tag(
    otk: &[u8; 32],
    aad: &[u8],
    ciphertext: &[u8],
) -> [u8; AEAD_TAG_BYTES] {
    let mut mac = Poly1305::new(otk);
    mac.update(aad);
    mac.pad16(aad.len());
    mac.update(ciphertext);
    mac.pad16(ciphertext.len());
    mac.update(&(aad.len() as u64).to_le_bytes());
    mac.update(&(ciphertext.len() as u64).to_le_bytes());
    mac.finalize()
}

/// Encrypts `buf` in place with RFC 8439 `ChaCha20-Poly1305` and returns the 16-byte tag.
pub fn chacha20_poly1305_encrypt_in_place(
    key: &[u8; AEAD_KEY_BYTES],
    nonce: &[u8; AEAD_NONCE_BYTES],
    aad: &[u8],
    buf: &mut [u8],
) -> [u8; AEAD_TAG_BYTES] {
    let block0 = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    let mut i = 0usize;
    while i < 32 {
        otk[i] = block0[i];
        i += 1;
    }
    chacha20_xor_in_place(key, 1, nonce, buf);
    poly1305_aead_tag(&otk, aad, buf)
}

/// Verifies the RFC 8439 Poly1305 tag BEFORE decrypting `buf` in place.
/// On authentication failure, `buf` is left completely untouched.
pub fn chacha20_poly1305_decrypt_in_place(
    key: &[u8; AEAD_KEY_BYTES],
    nonce: &[u8; AEAD_NONCE_BYTES],
    aad: &[u8],
    buf: &mut [u8],
    expected_tag: &[u8; AEAD_TAG_BYTES],
) -> Result<(), CryptoError> {
    let block0 = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    let mut i = 0usize;
    while i < 32 {
        otk[i] = block0[i];
        i += 1;
    }
    let computed_tag = poly1305_aead_tag(&otk, aad, buf);
    if !ct_eq_16(&computed_tag, expected_tag) {
        return Err(CryptoError::AuthenticationFailed);
    }
    chacha20_xor_in_place(key, 1, nonce, buf);
    Ok(())
}

// ============================================================================
// FIPS 202 SHA3-256 (Keccak-f[1600])
// ============================================================================

const KECCAK_RATE_BYTES: usize = 136;

const KECCAK_RC: [u64; 24] = [
    0x0000_0000_0000_0001,
    0x0000_0000_0000_8082,
    0x8000_0000_0000_808A,
    0x8000_0000_8000_8000,
    0x0000_0000_0000_808B,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8009,
    0x0000_0000_0000_008A,
    0x0000_0000_0000_0088,
    0x0000_0000_8000_8009,
    0x0000_0000_8000_000A,
    0x0000_0000_8000_808B,
    0x8000_0000_0000_008B,
    0x8000_0000_0000_8089,
    0x8000_0000_0000_8003,
    0x8000_0000_0000_8002,
    0x8000_0000_0000_0080,
    0x0000_0000_0000_800A,
    0x8000_0000_8000_000A,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8080,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8008,
];

const KECCAK_ROT: [[u32; 5]; 5] = [
    [0, 36, 3, 41, 18],
    [1, 44, 10, 45, 2],
    [62, 6, 43, 15, 61],
    [28, 55, 25, 21, 56],
    [27, 20, 39, 8, 14],
];

/// Executes the 24-round FIPS 202 `Keccak-f[1600]` permutation in place.
pub fn keccak_f1600(state: &mut [u64; 25]) {
    let mut round = 0usize;
    while round < 24 {
        // Theta
        let mut c = [0u64; 5];
        let mut x = 0usize;
        while x < 5 {
            c[x] = state[x] ^ state[x + 5] ^ state[x + 10] ^ state[x + 15] ^ state[x + 20];
            x += 1;
        }
        let mut d = [0u64; 5];
        x = 0;
        while x < 5 {
            d[x] = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
            x += 1;
        }
        x = 0;
        while x < 5 {
            let mut y = 0usize;
            while y < 5 {
                state[x + 5 * y] ^= d[x];
                y += 1;
            }
            x += 1;
        }

        // Rho + Pi
        let mut b = [0u64; 25];
        x = 0;
        while x < 5 {
            let mut y = 0usize;
            while y < 5 {
                b[y + 5 * ((2 * x + 3 * y) % 5)] = state[x + 5 * y].rotate_left(KECCAK_ROT[x][y]);
                y += 1;
            }
            x += 1;
        }

        // Chi
        x = 0;
        while x < 5 {
            let mut y = 0usize;
            while y < 5 {
                state[x + 5 * y] =
                    b[x + 5 * y] ^ ((!b[(x + 1) % 5 + 5 * y]) & b[(x + 2) % 5 + 5 * y]);
                y += 1;
            }
            x += 1;
        }

        // Iota
        state[0] ^= KECCAK_RC[round];
        round += 1;
    }
}

/// Streaming zero-heap FIPS 202 `SHA3-256` sponge hasher.
#[derive(Clone, Copy, Debug)]
pub struct Sha3_256 {
    state: [u64; 25],
    buf: [u8; KECCAK_RATE_BYTES],
    buf_len: usize,
}

impl Default for Sha3_256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha3_256 {
    /// Initializes an empty `SHA3-256` sponge state.
    pub const fn new() -> Self {
        Self {
            state: [0u64; 25],
            buf: [0u8; KECCAK_RATE_BYTES],
            buf_len: 0,
        }
    }

    fn absorb_block(&mut self, block: &[u8; KECCAK_RATE_BYTES]) {
        let mut i = 0usize;
        while i < KECCAK_RATE_BYTES / 8 {
            self.state[i] ^= read_le_u64(block, i * 8);
            i += 1;
        }
        keccak_f1600(&mut self.state);
    }

    /// Absorbs arbitrary bytes without heap allocation.
    pub fn update(&mut self, mut data: &[u8]) {
        if self.buf_len > 0 {
            let need = KECCAK_RATE_BYTES - self.buf_len;
            let take = if data.len() < need { data.len() } else { need };
            let mut i = 0usize;
            while i < take {
                self.buf[self.buf_len + i] = data[i];
                i += 1;
            }
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == KECCAK_RATE_BYTES {
                let block = self.buf;
                self.absorb_block(&block);
                self.buf_len = 0;
            }
        }

        while data.len() >= KECCAK_RATE_BYTES {
            let mut block = [0u8; KECCAK_RATE_BYTES];
            let mut i = 0usize;
            while i < KECCAK_RATE_BYTES {
                block[i] = data[i];
                i += 1;
            }
            self.absorb_block(&block);
            data = &data[KECCAK_RATE_BYTES..];
        }

        if !data.is_empty() {
            let mut i = 0usize;
            while i < data.len() {
                self.buf[i] = data[i];
                i += 1;
            }
            self.buf_len = data.len();
        }
    }

    /// Applies FIPS 202 `0x06 ... 0x80` padding and squeezes the 32-byte digest.
    pub fn finalize(mut self) -> [u8; SHA3_256_BYTES] {
        let mut i = self.buf_len;
        while i < KECCAK_RATE_BYTES {
            self.buf[i] = 0;
            i += 1;
        }
        self.buf[self.buf_len] ^= 0x06;
        self.buf[KECCAK_RATE_BYTES - 1] ^= 0x80;
        let block = self.buf;
        self.absorb_block(&block);

        let mut out = [0u8; SHA3_256_BYTES];
        let mut lane = 0usize;
        while lane < 4 {
            let w = self.state[lane].to_le_bytes();
            let mut b = 0usize;
            while b < 8 {
                out[lane * 8 + b] = w[b];
                b += 1;
            }
            lane += 1;
        }
        out
    }
}

/// Computes the FIPS 202 `SHA3-256` digest of `data`.
pub fn sha3_256(data: &[u8]) -> [u8; SHA3_256_BYTES] {
    let mut h = Sha3_256::new();
    h.update(data);
    h.finalize()
}

/// Computes a domain-separated Merkle leaf digest (`SHA3-256(0x00 || payload)`).
pub fn sha3_256_leaf(payload: &[u8]) -> [u8; SHA3_256_BYTES] {
    let mut h = Sha3_256::new();
    h.update(&[0x00]);
    h.update(payload);
    h.finalize()
}

/// Computes a domain-separated Merkle internal node (`SHA3-256(0x01 || left || right)`).
pub fn sha3_256_pair(
    left: &[u8; SHA3_256_BYTES],
    right: &[u8; SHA3_256_BYTES],
) -> [u8; SHA3_256_BYTES] {
    let mut h = Sha3_256::new();
    h.update(&[0x01]);
    h.update(left);
    h.update(right);
    h.finalize()
}

/// Computes the zero-heap `SHA3-256` Merkle root over `1..=MAX_MERKLE_LEAVES` leaf digests.
pub fn compute_merkle_root(
    leaves: &[[u8; SHA3_256_BYTES]],
) -> Result<[u8; SHA3_256_BYTES], CryptoError> {
    if leaves.is_empty() || leaves.len() > MAX_MERKLE_LEAVES {
        return Err(CryptoError::InvalidLeafCount);
    }
    let mut level = [[0u8; SHA3_256_BYTES]; MAX_MERKLE_LEAVES];
    let mut len = leaves.len();
    let mut i = 0usize;
    while i < len {
        level[i] = leaves[i];
        i += 1;
    }

    while len > 1 {
        let mut next = [[0u8; SHA3_256_BYTES]; MAX_MERKLE_LEAVES];
        let mut next_len = 0usize;
        let mut idx = 0usize;
        while idx < len {
            let left = level[idx];
            let right = if idx + 1 < len { level[idx + 1] } else { left };
            next[next_len] = sha3_256_pair(&left, &right);
            next_len += 1;
            idx += 2;
        }
        level = next;
        len = next_len;
    }
    Ok(level[0])
}

/// Builds a bounded zero-heap [`Sha3MerkleProof`] for `leaf_index`.
pub fn build_merkle_proof(
    leaves: &[[u8; SHA3_256_BYTES]],
    leaf_index: usize,
) -> Result<Sha3MerkleProof, CryptoError> {
    if leaves.is_empty() || leaves.len() > MAX_MERKLE_LEAVES {
        return Err(CryptoError::InvalidLeafCount);
    }
    if leaf_index >= leaves.len() {
        return Err(CryptoError::LeafIndexOutOfBounds);
    }

    let mut level = [[0u8; SHA3_256_BYTES]; MAX_MERKLE_LEAVES];
    let mut len = leaves.len();
    let mut i = 0usize;
    while i < len {
        level[i] = leaves[i];
        i += 1;
    }

    let mut proof = Sha3MerkleProof {
        leaf: leaves[leaf_index],
        siblings: [[0u8; SHA3_256_BYTES]; MAX_MERKLE_DEPTH],
        depth: 0,
        direction_mask: 0,
    };

    let mut cursor = leaf_index;
    while len > 1 {
        if proof.depth >= MAX_MERKLE_DEPTH {
            return Err(CryptoError::MerkleDepthExceeded);
        }
        if (cursor & 1) == 0 {
            let sib = if cursor + 1 < len {
                level[cursor + 1]
            } else {
                level[cursor]
            };
            proof.siblings[proof.depth] = sib;
        } else {
            proof.siblings[proof.depth] = level[cursor - 1];
            proof.direction_mask |= 1u16 << proof.depth;
        }
        proof.depth += 1;

        let mut next = [[0u8; SHA3_256_BYTES]; MAX_MERKLE_LEAVES];
        let mut next_len = 0usize;
        let mut idx = 0usize;
        while idx < len {
            let left = level[idx];
            let right = if idx + 1 < len { level[idx + 1] } else { left };
            next[next_len] = sha3_256_pair(&left, &right);
            next_len += 1;
            idx += 2;
        }
        level = next;
        len = next_len;
        cursor /= 2;
    }

    Ok(proof)
}

/// Cryptographically verifies a [`Sha3MerkleProof`] against `expected_root`
/// using real FIPS 202 `SHA3-256` hashing.
pub fn verify_merkle_proof(
    proof: &Sha3MerkleProof,
    expected_root: &[u8; SHA3_256_BYTES],
) -> Result<bool, CryptoError> {
    if proof.depth > MAX_MERKLE_DEPTH {
        return Err(CryptoError::MerkleDepthExceeded);
    }
    let mut current = proof.leaf;
    let mut i = 0usize;
    while i < proof.depth {
        let sib_on_left = ((proof.direction_mask >> i) & 1) == 1;
        current = if sib_on_left {
            sha3_256_pair(&proof.siblings[i], &current)
        } else {
            sha3_256_pair(&current, &proof.siblings[i])
        };
        i += 1;
    }
    Ok(current == *expected_root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_decode<const N: usize>(s: &str) -> [u8; N] {
        let b = s.as_bytes();
        let mut out = [0u8; N];
        let mut i = 0usize;
        while i < N {
            let hi = hex_nibble(b[i * 2]);
            let lo = hex_nibble(b[i * 2 + 1]);
            out[i] = (hi << 4) | lo;
            i += 1;
        }
        out
    }

    fn hex_nibble(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => panic!("invalid hex byte"),
        }
    }

    #[test]
    fn rfc8439_chacha20_block_vector() {
        let mut key = [0u8; 32];
        let mut i = 0usize;
        while i < 32 {
            key[i] = i as u8;
            i += 1;
        }
        let nonce: [u8; 12] = hex_decode("000000090000004a00000000");
        let block = chacha20_block(&key, 1, &nonce);
        let expected: [u8; 64] = hex_decode(
            "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4e\
             d2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e",
        );
        assert_eq!(block, expected);
    }

    #[test]
    fn rfc8439_poly1305_vector() {
        let key: [u8; 32] =
            hex_decode("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b");
        let msg = b"Cryptographic Forum Research Group";
        let tag = poly1305_mac(&key, msg);
        let expected: [u8; 16] = hex_decode("a8061dc1305136c6c22b8baf0c0127a9");
        assert_eq!(tag, expected);
    }

    #[test]
    fn rfc8439_chacha20_poly1305_aead_vector_and_tamper_rejection() {
        let key: [u8; 32] =
            hex_decode("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f");
        let nonce: [u8; 12] = hex_decode("070000004041424344454647");
        let aad: [u8; 12] = hex_decode("50515253c0c1c2c3c4c5c6c7");
        let plaintext = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let expected_ct: [u8; 114] = hex_decode(
            "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d6\
             3dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b36\
             92ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc\
             3ff4def08e4b7a9de576d26586cec64b6116",
        );
        let expected_tag: [u8; 16] = hex_decode("1ae10b594f09e26a7e902ecbd0600691");

        let mut buf = *plaintext;
        let tag = chacha20_poly1305_encrypt_in_place(&key, &nonce, &aad, &mut buf);
        assert_eq!(buf, expected_ct);
        assert_eq!(tag, expected_tag);

        // Tampered ciphertext must be rejected without modifying buffer
        let mut tampered = buf;
        tampered[0] ^= 0x01;
        let untouched = tampered;
        assert_eq!(
            chacha20_poly1305_decrypt_in_place(&key, &nonce, &aad, &mut tampered, &tag),
            Err(CryptoError::AuthenticationFailed)
        );
        assert_eq!(tampered, untouched);

        // Valid decrypt restores plaintext byte-for-byte
        assert_eq!(
            chacha20_poly1305_decrypt_in_place(&key, &nonce, &aad, &mut buf, &tag),
            Ok(())
        );
        assert_eq!(&buf, plaintext);
    }

    #[test]
    fn fips202_sha3_256_nist_vectors() {
        let empty = sha3_256(b"");
        let expected_empty: [u8; 32] =
            hex_decode("a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a");
        assert_eq!(empty, expected_empty);

        let abc = sha3_256(b"abc");
        let expected_abc: [u8; 32] =
            hex_decode("3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532");
        assert_eq!(abc, expected_abc);
    }

    #[test]
    fn merkle_tree_build_verify_and_tamper_detection() {
        let leaves = [
            sha3_256_leaf(b"afs-block-0"),
            sha3_256_leaf(b"afs-block-1"),
            sha3_256_leaf(b"afs-block-2"),
            sha3_256_leaf(b"afs-block-3"),
            sha3_256_leaf(b"afs-block-4"),
        ];
        let root = compute_merkle_root(&leaves).expect("root ok");
        let mut i = 0usize;
        while i < leaves.len() {
            let proof = build_merkle_proof(&leaves, i).expect("proof ok");
            assert_eq!(verify_merkle_proof(&proof, &root), Ok(true));
            let mut bad = proof;
            bad.leaf[0] ^= 0xFF;
            assert_eq!(verify_merkle_proof(&bad, &root), Ok(false));
            i += 1;
        }
    }
}
