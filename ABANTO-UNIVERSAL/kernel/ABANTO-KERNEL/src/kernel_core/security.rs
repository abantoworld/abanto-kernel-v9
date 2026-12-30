// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)
// Environment: #![no_std], zero unsafe, zero alloc

//! Capability token generation packing and monotonic rights verification.
//!
//! Operates directly over the existing v1.0 `AbantoCapToken(pub u64)` wire type
//! without modifying `abanto-ipc-protocol` or breaking ABI compatibility:
//! - Lower 32 bits: slot index (`slot: u32`)
//! - Upper 32 bits: ABA-prevention generation counter (`generation: u32`)

use abanto_ipc_protocol::AbantoCapToken;
use abanto_kernel_abi::AbantoCapRights;

/// Errors emitted by capability policy and token verification checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapPolicyError {
    /// Provided token was empty or had a zero generation counter.
    InvalidToken,
    /// Provided token slot or generation did not match the live table entry.
    StaleOrMismatchedToken,
    /// Parent capability lacked [`AbantoCapRights::ATTENUATE`] permission.
    AttenuationForbidden,
    /// Requested child rights exceeded the parent capability's rights.
    RightsEscalationDenied,
}

/// Unpacked ABA-safe view of a capability token stored inside `AbantoCapToken(u64)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapSlotHandle {
    /// Table slot index.
    pub slot: u32,
    /// Monotonic generation counter protecting against slot reuse (ABA).
    pub generation: u32,
}

impl CapSlotHandle {
    /// Packs `(slot, generation)` into a v1.0 `AbantoCapToken(u64)`.
    #[inline]
    pub const fn pack(self) -> AbantoCapToken {
        AbantoCapToken(((self.generation as u64) << 32) | (self.slot as u64))
    }

    /// Unpacks an `AbantoCapToken(u64)` and validates that its generation is non-zero.
    #[inline]
    pub const fn unpack(token: AbantoCapToken) -> Result<Self, CapPolicyError> {
        let generation = (token.0 >> 32) as u32;
        let slot = token.0 as u32;
        if token.0 == 0 || generation == 0 {
            return Err(CapPolicyError::InvalidToken);
        }
        Ok(Self { slot, generation })
    }
}

/// Minimal in-kernel capability table entry metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapTableEntry {
    /// Live generation assigned to this slot.
    pub generation: u32,
    /// Effective capability rights attached to this entry.
    pub rights: AbantoCapRights,
    /// Whether the entry is currently active (not revoked).
    pub active: bool,
}

/// Verifies that `presented` matches the active `slot_index` and live generation.
pub const fn verify_token_match(
    presented: AbantoCapToken,
    slot_index: u32,
    entry: CapTableEntry,
) -> Result<AbantoCapRights, CapPolicyError> {
    if !entry.active || entry.generation == 0 {
        return Err(CapPolicyError::StaleOrMismatchedToken);
    }
    let handle = match CapSlotHandle::unpack(presented) {
        Ok(h) => h,
        Err(e) => return Err(e),
    };
    if handle.slot != slot_index || handle.generation != entry.generation {
        return Err(CapPolicyError::StaleOrMismatchedToken);
    }
    Ok(entry.rights)
}

/// Enforces strictly monotonic capability attenuation:
/// - `parent` must grant [`AbantoCapRights::ATTENUATE`]
/// - `requested_child` must be a subset of `parent`
pub const fn check_rights_attenuation(
    parent: AbantoCapRights,
    requested_child: AbantoCapRights,
) -> Result<AbantoCapRights, CapPolicyError> {
    if (parent.0 & AbantoCapRights::ATTENUATE.0) == 0 {
        return Err(CapPolicyError::AttenuationForbidden);
    }
    if !parent.is_superset_of(requested_child) {
        return Err(CapPolicyError::RightsEscalationDenied);
    }
    Ok(parent.restrict(requested_child))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_unpack_and_aba_generation_rejection() {
        let h = CapSlotHandle {
            slot: 42,
            generation: 7,
        };
        let tok = h.pack();
        assert_eq!(CapSlotHandle::unpack(tok), Ok(h));
        assert_eq!(
            CapSlotHandle::unpack(AbantoCapToken::EMPTY),
            Err(CapPolicyError::InvalidToken)
        );
        // Zero generation rejected even when slot is non-zero.
        assert_eq!(
            CapSlotHandle::unpack(AbantoCapToken(42)),
            Err(CapPolicyError::InvalidToken)
        );

        let entry = CapTableEntry {
            generation: 8,
            rights: AbantoCapRights::READ,
            active: true,
        };
        assert_eq!(
            verify_token_match(tok, 42, entry),
            Err(CapPolicyError::StaleOrMismatchedToken)
        );
        let live_tok = CapSlotHandle {
            slot: 42,
            generation: 8,
        }
        .pack();
        assert_eq!(verify_token_match(live_tok, 42, entry), Ok(AbantoCapRights::READ));
    }

    #[test]
    fn monotonic_attenuation_enforced() {
        let parent = AbantoCapRights(AbantoCapRights::READ.0 | AbantoCapRights::ATTENUATE.0);
        assert_eq!(
            check_rights_attenuation(parent, AbantoCapRights::READ),
            Ok(AbantoCapRights::READ)
        );
        assert_eq!(
            check_rights_attenuation(parent, AbantoCapRights::WRITE),
            Err(CapPolicyError::RightsEscalationDenied)
        );
        assert_eq!(
            check_rights_attenuation(AbantoCapRights::READ, AbantoCapRights::READ),
            Err(CapPolicyError::AttenuationForbidden)
        );
    }
}
