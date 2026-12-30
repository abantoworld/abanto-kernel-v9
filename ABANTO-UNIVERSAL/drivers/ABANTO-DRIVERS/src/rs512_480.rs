// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abantofs.adm`, `abantofs_v25.adm` · ADM8 · Ring-3)
// Environment: #![no_std], zero unsafe, zero alloc

//! Zero-heap **`GF(2^8)` Reed-Solomon** erasure coding engine for **`AFS-ULTIMA`**.
//!
//! Field specification:
//! - Finite field: `GF(2^8)` with primitive polynomial `x^8 + x^4 + x^3 + x^2 + 1` (`0x11D`).
//! - Systematic Cauchy MDS encoding matrix `M[r, c] = 1 / ((k + r) ^ c)` over `GF(2^8)`
//!   (every square submatrix is provably invertible when `k + m <= 256`).
//!
//! Mathematical honesty note:
//! - Over `GF(2^8)`, a single codeword has maximum length `n <= 256`.
//! - Therefore **`RS(512, 480)`** (`480` data shards + `32` parity shards) is realized cleanly as a
//!   **2-bank interleaved Extended `RS(256, 240)`** stripe (`2 * 240 = 480` data, `2 * 16 = 32` parity),
//!   recovering up to **32 missing or Merkle-flagged corrupt shards** (16 per bank) with zero heap!
//! - We also expose **`rs255_223_encode` / `rs255_223_decode_erasures`** (`k = 223, m = 32`), which
//!   recovers **ANY 32 arbitrary shard erasures** inside a single `GF(2^8)` codeword.
//!
//! Because `AFS-ULTIMA` pairs every shard with a `SHA3-256` Merkle digest, any corrupted block is
//! identified by hash failure and promoted to a known erasure prior to `GF(2^8)` inversion.

/// Irreducible reduction polynomial `0x11D` (`x^8 + x^4 + x^3 + x^2 + 1`).
pub const GF256_POLY: u16 = 0x011D;

/// Single-bank data shard count for 2-bank interleaved `RS(512, 480)`.
pub const RS256_DATA_SHARDS: usize = 240;

/// Single-bank parity shard count for 2-bank interleaved `RS(512, 480)`.
pub const RS256_PARITY_SHARDS: usize = 16;

/// Single-bank total shard count (`240 + 16 = 256`).
pub const RS256_TOTAL_SHARDS: usize = 256;

/// Full interleaved `RS(512, 480)` data shard count (`2 * 240 = 480`).
pub const RS512_DATA_SHARDS: usize = 480;

/// Full interleaved `RS(512, 480)` parity shard count (`2 * 16 = 32`).
pub const RS512_PARITY_SHARDS: usize = 32;

/// Full interleaved `RS(512, 480)` total shard count (`480 + 32 = 512`).
pub const RS512_TOTAL_SHARDS: usize = 512;

/// Single-codeword 32-parity `RS(255, 223)` data shard count.
pub const RS255_DATA_SHARDS: usize = 223;

/// Single-codeword 32-parity `RS(255, 223)` parity shard count.
pub const RS255_PARITY_SHARDS: usize = 32;

/// Single-codeword 32-parity `RS(255, 223)` total shard count.
pub const RS255_TOTAL_SHARDS: usize = 255;

/// Errors emitted by the `GF(2^8)` Reed-Solomon erasure solver.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RsError {
    /// Missing or Merkle-flagged corrupt shard count exceeded parity capacity.
    TooManyErasures = 1,
    /// Cauchy elimination encountered a singular pivot (invalid inputs).
    SingularMatrix = 2,
    /// Attempted division or inversion of zero in `GF(2^8)`.
    DivisionByZero = 3,
}

// ============================================================================
// Pure constant-time GF(2^8) arithmetic (polynomial 0x11D)
// ============================================================================

/// Adds (or subtracts) two elements in `GF(2^8)`.
#[inline]
pub const fn gf256_add(a: u8, b: u8) -> u8 {
    a ^ b
}

/// Multiplies two elements in `GF(2^8)` modulo `0x11D` without lookup tables.
#[inline]
pub const fn gf256_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p: u8 = 0;
    let mut i = 0usize;
    while i < 8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1D;
        }
        b >>= 1;
        i += 1;
    }
    p
}

/// Raises `base` to `exp` in `GF(2^8)`.
#[inline]
pub const fn gf256_pow(mut base: u8, mut exp: u8) -> u8 {
    let mut result: u8 = 1;
    while exp > 0 {
        if (exp & 1) != 0 {
            result = gf256_mul(result, base);
        }
        base = gf256_mul(base, base);
        exp >>= 1;
    }
    result
}

/// Computes the multiplicative inverse in `GF(2^8)` via Fermat (`a^254`).
#[inline]
pub const fn gf256_inv(a: u8) -> Result<u8, RsError> {
    if a == 0 {
        return Err(RsError::DivisionByZero);
    }
    Ok(gf256_pow(a, 254))
}

#[inline]
const fn cauchy_coeff(k: usize, parity_row: usize, data_col: usize) -> u8 {
    let denom = ((k + parity_row) ^ data_col) as u8;
    // Since k + m <= 256 and data_col < k <= k + parity_row, denom is strictly non-zero.
    gf256_pow(denom, 254)
}

/// Inverts a `d x d` matrix over `GF(2^8)` in place using a fixed-capacity stack buffer.
fn invert_gf256_matrix<const MAX_D: usize>(
    src: &[[u8; MAX_D]; MAX_D],
    d: usize,
) -> Result<[[u8; MAX_D]; MAX_D], RsError> {
    let mut a = [[0u8; MAX_D]; MAX_D];
    let mut inv = [[0u8; MAX_D]; MAX_D];

    let mut r = 0usize;
    while r < d {
        let mut c = 0usize;
        while c < d {
            a[r][c] = src[r][c];
            c += 1;
        }
        inv[r][r] = 1;
        r += 1;
    }

    let mut col = 0usize;
    while col < d {
        let mut pivot_row = d;
        let mut search = col;
        while search < d {
            if a[search][col] != 0 {
                pivot_row = search;
                break;
            }
            search += 1;
        }
        if pivot_row == d {
            return Err(RsError::SingularMatrix);
        }
        if pivot_row != col {
            let mut j = 0usize;
            while j < d {
                let tmp_a = a[col][j];
                a[col][j] = a[pivot_row][j];
                a[pivot_row][j] = tmp_a;
                let tmp_i = inv[col][j];
                inv[col][j] = inv[pivot_row][j];
                inv[pivot_row][j] = tmp_i;
                j += 1;
            }
        }

        let inv_p = gf256_inv(a[col][col])?;
        let mut j = 0usize;
        while j < d {
            a[col][j] = gf256_mul(a[col][j], inv_p);
            inv[col][j] = gf256_mul(inv[col][j], inv_p);
            j += 1;
        }

        let mut row = 0usize;
        while row < d {
            if row != col && a[row][col] != 0 {
                let factor = a[row][col];
                let mut j2 = 0usize;
                while j2 < d {
                    a[row][j2] ^= gf256_mul(factor, a[col][j2]);
                    inv[row][j2] ^= gf256_mul(factor, inv[col][j2]);
                    j2 += 1;
                }
            }
            row += 1;
        }
        col += 1;
    }

    Ok(inv)
}

// ============================================================================
// Single-bank Extended Cauchy RS(256, 240) over GF(2^8)
// ============================================================================

/// Encodes `240` data bytes into `16` systematic Cauchy parity bytes over `GF(2^8)`.
pub fn rs256_240_encode(data: &[u8; RS256_DATA_SHARDS]) -> [u8; RS256_PARITY_SHARDS] {
    let mut parity = [0u8; RS256_PARITY_SHARDS];
    let mut r = 0usize;
    while r < RS256_PARITY_SHARDS {
        let mut acc = 0u8;
        let mut c = 0usize;
        while c < RS256_DATA_SHARDS {
            acc ^= gf256_mul(cauchy_coeff(RS256_DATA_SHARDS, r, c), data[c]);
            c += 1;
        }
        parity[r] = acc;
        r += 1;
    }
    parity
}

/// Reconstructs up to `16` erased/corrupt shards in an `RS(256, 240)` bank
/// (and heals any missing parity bytes once data is restored).
pub fn rs256_240_decode_erasures(
    shards: &mut [u8; RS256_TOTAL_SHARDS],
    present: &[bool; RS256_TOTAL_SHARDS],
) -> Result<(), RsError> {
    let mut missing_data = [0usize; RS256_PARITY_SHARDS];
    let mut missing_count = 0usize;
    let mut c = 0usize;
    while c < RS256_DATA_SHARDS {
        if !present[c] {
            if missing_count >= RS256_PARITY_SHARDS {
                return Err(RsError::TooManyErasures);
            }
            missing_data[missing_count] = c;
            missing_count += 1;
        }
        c += 1;
    }

    if missing_count > 0 {
        let mut use_parity = [0usize; RS256_PARITY_SHARDS];
        let mut avail_parity = 0usize;
        let mut p = 0usize;
        while p < RS256_PARITY_SHARDS && avail_parity < missing_count {
            if present[RS256_DATA_SHARDS + p] {
                use_parity[avail_parity] = p;
                avail_parity += 1;
            }
            p += 1;
        }
        if avail_parity < missing_count {
            return Err(RsError::TooManyErasures);
        }

        let mut mat = [[0u8; RS256_PARITY_SHARDS]; RS256_PARITY_SHARDS];
        let mut rhs = [0u8; RS256_PARITY_SHARDS];
        let mut ri = 0usize;
        while ri < missing_count {
            let pr = use_parity[ri];
            let mut acc = shards[RS256_DATA_SHARDS + pr];
            let mut col = 0usize;
            while col < RS256_DATA_SHARDS {
                if present[col] {
                    acc ^= gf256_mul(cauchy_coeff(RS256_DATA_SHARDS, pr, col), shards[col]);
                }
                col += 1;
            }
            rhs[ri] = acc;

            let mut mi = 0usize;
            while mi < missing_count {
                mat[ri][mi] = cauchy_coeff(RS256_DATA_SHARDS, pr, missing_data[mi]);
                mi += 1;
            }
            ri += 1;
        }

        let inv = invert_gf256_matrix(&mat, missing_count)?;
        let mut mi = 0usize;
        while mi < missing_count {
            let mut val = 0u8;
            let mut j = 0usize;
            while j < missing_count {
                val ^= gf256_mul(inv[mi][j], rhs[j]);
                j += 1;
            }
            shards[missing_data[mi]] = val;
            mi += 1;
        }
    }

    // Recompute any missing parity symbols so the entire 256-shard bank is healthy.
    let mut p = 0usize;
    while p < RS256_PARITY_SHARDS {
        if !present[RS256_DATA_SHARDS + p] {
            let mut acc = 0u8;
            let mut col = 0usize;
            while col < RS256_DATA_SHARDS {
                acc ^= gf256_mul(cauchy_coeff(RS256_DATA_SHARDS, p, col), shards[col]);
                col += 1;
            }
            shards[RS256_DATA_SHARDS + p] = acc;
        }
        p += 1;
    }

    Ok(())
}

// ============================================================================
// 2-Bank Interleaved RS(512, 480) over GF(2^8) (recovers up to 32 shards)
// ============================================================================

/// Encodes a full `480`-shard `RS(512, 480)` stripe into `32` parity shards
/// (bank 0 = even data indices, bank 1 = odd data indices).
pub fn rs512_480_encode(data: &[u8; RS512_DATA_SHARDS]) -> [u8; RS512_PARITY_SHARDS] {
    let mut even_data = [0u8; RS256_DATA_SHARDS];
    let mut odd_data = [0u8; RS256_DATA_SHARDS];
    let mut i = 0usize;
    while i < RS256_DATA_SHARDS {
        even_data[i] = data[i * 2];
        odd_data[i] = data[i * 2 + 1];
        i += 1;
    }
    let even_parity = rs256_240_encode(&even_data);
    let odd_parity = rs256_240_encode(&odd_data);

    let mut out = [0u8; RS512_PARITY_SHARDS];
    let mut p = 0usize;
    while p < RS256_PARITY_SHARDS {
        out[p] = even_parity[p];
        out[RS256_PARITY_SHARDS + p] = odd_parity[p];
        p += 1;
    }
    out
}

/// Recovers up to `32` missing or Merkle-flagged corrupt shards (`16` per bank)
/// in an `RS(512, 480)` interleaved `GF(2^8)` stripe and returns the repaired shard count.
pub fn rs512_480_decode_erasures(
    shards: &mut [u8; RS512_TOTAL_SHARDS],
    present: &[bool; RS512_TOTAL_SHARDS],
) -> Result<usize, RsError> {
    let mut even_shards = [0u8; RS256_TOTAL_SHARDS];
    let mut even_present = [false; RS256_TOTAL_SHARDS];
    let mut odd_shards = [0u8; RS256_TOTAL_SHARDS];
    let mut odd_present = [false; RS256_TOTAL_SHARDS];

    let mut repaired = 0usize;
    let mut i = 0usize;
    while i < RS512_TOTAL_SHARDS {
        if !present[i] {
            repaired += 1;
        }
        i += 1;
    }

    let mut d = 0usize;
    while d < RS256_DATA_SHARDS {
        even_shards[d] = shards[d * 2];
        even_present[d] = present[d * 2];
        odd_shards[d] = shards[d * 2 + 1];
        odd_present[d] = present[d * 2 + 1];
        d += 1;
    }
    let mut p = 0usize;
    while p < RS256_PARITY_SHARDS {
        even_shards[RS256_DATA_SHARDS + p] = shards[RS512_DATA_SHARDS + p];
        even_present[RS256_DATA_SHARDS + p] = present[RS512_DATA_SHARDS + p];
        odd_shards[RS256_DATA_SHARDS + p] = shards[RS512_DATA_SHARDS + RS256_PARITY_SHARDS + p];
        odd_present[RS256_DATA_SHARDS + p] = present[RS512_DATA_SHARDS + RS256_PARITY_SHARDS + p];
        p += 1;
    }

    rs256_240_decode_erasures(&mut even_shards, &even_present)?;
    rs256_240_decode_erasures(&mut odd_shards, &odd_present)?;

    d = 0;
    while d < RS256_DATA_SHARDS {
        shards[d * 2] = even_shards[d];
        shards[d * 2 + 1] = odd_shards[d];
        d += 1;
    }
    p = 0;
    while p < RS256_PARITY_SHARDS {
        shards[RS512_DATA_SHARDS + p] = even_shards[RS256_DATA_SHARDS + p];
        shards[RS512_DATA_SHARDS + RS256_PARITY_SHARDS + p] = odd_shards[RS256_DATA_SHARDS + p];
        p += 1;
    }

    Ok(repaired)
}

// ============================================================================
// Single-codeword RS(255, 223) over GF(2^8) (ANY 32 erasures in one codeword)
// ============================================================================

/// Encodes `223` data bytes into `32` systematic Cauchy parity bytes over `GF(2^8)`.
pub fn rs255_223_encode(data: &[u8; RS255_DATA_SHARDS]) -> [u8; RS255_PARITY_SHARDS] {
    let mut parity = [0u8; RS255_PARITY_SHARDS];
    let mut r = 0usize;
    while r < RS255_PARITY_SHARDS {
        let mut acc = 0u8;
        let mut c = 0usize;
        while c < RS255_DATA_SHARDS {
            acc ^= gf256_mul(cauchy_coeff(RS255_DATA_SHARDS, r, c), data[c]);
            c += 1;
        }
        parity[r] = acc;
        r += 1;
    }
    parity
}

/// Reconstructs ANY `32` missing/corrupt shard positions in a single `RS(255, 223)` codeword.
pub fn rs255_223_decode_erasures(
    shards: &mut [u8; RS255_TOTAL_SHARDS],
    present: &[bool; RS255_TOTAL_SHARDS],
) -> Result<usize, RsError> {
    let mut repaired = 0usize;
    let mut missing_data = [0usize; RS255_PARITY_SHARDS];
    let mut missing_count = 0usize;
    let mut c = 0usize;
    while c < RS255_DATA_SHARDS {
        if !present[c] {
            if missing_count >= RS255_PARITY_SHARDS {
                return Err(RsError::TooManyErasures);
            }
            missing_data[missing_count] = c;
            missing_count += 1;
            repaired += 1;
        }
        c += 1;
    }

    if missing_count > 0 {
        let mut use_parity = [0usize; RS255_PARITY_SHARDS];
        let mut avail_parity = 0usize;
        let mut p = 0usize;
        while p < RS255_PARITY_SHARDS && avail_parity < missing_count {
            if present[RS255_DATA_SHARDS + p] {
                use_parity[avail_parity] = p;
                avail_parity += 1;
            }
            p += 1;
        }
        if avail_parity < missing_count {
            return Err(RsError::TooManyErasures);
        }

        let mut mat = [[0u8; RS255_PARITY_SHARDS]; RS255_PARITY_SHARDS];
        let mut rhs = [0u8; RS255_PARITY_SHARDS];
        let mut ri = 0usize;
        while ri < missing_count {
            let pr = use_parity[ri];
            let mut acc = shards[RS255_DATA_SHARDS + pr];
            let mut col = 0usize;
            while col < RS255_DATA_SHARDS {
                if present[col] {
                    acc ^= gf256_mul(cauchy_coeff(RS255_DATA_SHARDS, pr, col), shards[col]);
                }
                col += 1;
            }
            rhs[ri] = acc;

            let mut mi = 0usize;
            while mi < missing_count {
                mat[ri][mi] = cauchy_coeff(RS255_DATA_SHARDS, pr, missing_data[mi]);
                mi += 1;
            }
            ri += 1;
        }

        let inv = invert_gf256_matrix(&mat, missing_count)?;
        let mut mi = 0usize;
        while mi < missing_count {
            let mut val = 0u8;
            let mut j = 0usize;
            while j < missing_count {
                val ^= gf256_mul(inv[mi][j], rhs[j]);
                j += 1;
            }
            shards[missing_data[mi]] = val;
            mi += 1;
        }
    }

    let mut p = 0usize;
    while p < RS255_PARITY_SHARDS {
        if !present[RS255_DATA_SHARDS + p] {
            repaired += 1;
            let mut acc = 0u8;
            let mut col = 0usize;
            while col < RS255_DATA_SHARDS {
                acc ^= gf256_mul(cauchy_coeff(RS255_DATA_SHARDS, p, col), shards[col]);
                col += 1;
            }
            shards[RS255_DATA_SHARDS + p] = acc;
        }
        p += 1;
    }

    Ok(repaired)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gf256_field_axioms_hold() {
        let mut x = 1u16;
        while x <= 255 {
            let a = x as u8;
            let inv = gf256_inv(a).expect("non-zero has inverse");
            assert_eq!(gf256_mul(a, inv), 1);
            x += 1;
        }
        assert_eq!(gf256_inv(0), Err(RsError::DivisionByZero));
        assert_eq!(gf256_mul(0x57, 0x83), 0x31);
        assert_eq!(gf256_mul(0x8E, 0x02), 0x01);
    }

    #[test]
    fn rs512_480_recovers_32_lost_and_corrupt_shards_exactly() {
        let mut data = [0u8; RS512_DATA_SHARDS];
        let mut i = 0usize;
        while i < RS512_DATA_SHARDS {
            data[i] = ((i * 37 + 13) & 0xFF) as u8;
            i += 1;
        }
        let parity = rs512_480_encode(&data);

        let mut shards = [0u8; RS512_TOTAL_SHARDS];
        let mut present = [true; RS512_TOTAL_SHARDS];
        i = 0;
        while i < RS512_DATA_SHARDS {
            shards[i] = data[i];
            i += 1;
        }
        i = 0;
        while i < RS512_PARITY_SHARDS {
            shards[RS512_DATA_SHARDS + i] = parity[i];
            i += 1;
        }

        // Erase/corrupt 16 shards in even bank + 16 shards in odd bank = 32 shards total!
        let mut k = 0usize;
        while k < 16 {
            let even_idx = k * 24;
            let odd_idx = k * 24 + 1;
            shards[even_idx] = 0xAA;
            present[even_idx] = false;
            shards[odd_idx] = 0x55;
            present[odd_idx] = false;
            k += 1;
        }

        assert_eq!(rs512_480_decode_erasures(&mut shards, &present), Ok(32));
        i = 0;
        while i < RS512_DATA_SHARDS {
            assert_eq!(shards[i], data[i]);
            i += 1;
        }

        // 33rd erasure exceeds parity capacity and must return TooManyErasures
        present[478] = false;
        assert_eq!(
            rs512_480_decode_erasures(&mut shards, &present),
            Err(RsError::TooManyErasures)
        );
    }

    #[test]
    fn rs255_223_recovers_any_32_arbitrary_erasures_in_single_codeword() {
        let mut data = [0u8; RS255_DATA_SHARDS];
        let mut i = 0usize;
        while i < RS255_DATA_SHARDS {
            data[i] = ((i * 53 + 7) & 0xFF) as u8;
            i += 1;
        }
        let parity = rs255_223_encode(&data);
        let mut shards = [0u8; RS255_TOTAL_SHARDS];
        let mut present = [true; RS255_TOTAL_SHARDS];
        i = 0;
        while i < RS255_DATA_SHARDS {
            shards[i] = data[i];
            i += 1;
        }
        i = 0;
        while i < RS255_PARITY_SHARDS {
            shards[RS255_DATA_SHARDS + i] = parity[i];
            i += 1;
        }

        let mut erased = 0usize;
        let mut idx = 0usize;
        while idx < RS255_TOTAL_SHARDS {
            shards[idx] = 0xEE;
            present[idx] = false;
            erased += 1;
            idx += 8;
        }
        assert_eq!(erased, 32);

        assert_eq!(rs255_223_decode_erasures(&mut shards, &present), Ok(32));
        i = 0;
        while i < RS255_DATA_SHARDS {
            assert_eq!(shards[i], data[i]);
            i += 1;
        }
    }
}
