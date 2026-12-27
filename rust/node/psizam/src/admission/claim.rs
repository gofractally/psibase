//! WHAT THE CODE A CLAIM NAMES MAY NOT HOLD
//! (`doc/consensus/claims.md`, section 7).
//!
//! A claim's run is counted, and the count weighs no operator of floats,
//! none of vectors and no atomic one. So code that is run counted holds
//! none of them, and none of their types: where code is admitted for a
//! claim ([`super::admit_for_a_claim`]), what admission admits is refused
//! if it holds
//!
//! * the value type f32, f64 or v128, wherever a value type is written: in
//!   a function type, a global, a local, the type of a block, a loop or an
//!   if, a `select` with a type;
//! * an operator of floats ([`is_float_operator`], and the eight
//!   saturating truncations, 0xFC 0 to 7);
//! * any operator of the prefix 0xFD (vectors) or of the prefix 0xFE
//!   (atomic).
//!
//! THIS IS NO PART OF THE PORT. The parser does what psizam's does, and
//! besides notes the first of these it reads ([`Notes`]); a note changes
//! nothing of what the parser does, and nothing but the rule for a claim's
//! code asks for it. The rule is asked of what admission admitted, so
//! admission's own refusal of a module comes first.
//!
//! Two things the rule does not say, because no admitted module has them:
//! a shared memory, and a global the module imports (which has a type
//! too). The first pass refuses a shared memory and every import but a
//! function, for every code. `tests/claim_code.rs` holds admission to
//! that: its test of them fails if one is ever admitted, and then the rule
//! has them to say.

use super::tables::{F32, F64, V128};
use std::fmt;

/// What was found in a module that the code a claim names may not hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Found {
    /// The value type f32, f64 or v128 (its byte).
    Type(u8),
    /// A one-byte operator of floats.
    Float(u8),
    /// A saturating truncation of a float: 0xFC and this.
    FloatTruncation(u32),
    /// An operator of vectors: 0xFD and this.
    Vector(u32),
    /// An atomic operator: 0xFE and this.
    Atomic(u32),
}

impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Found::Type(F32) => f.write_str("the type f32"),
            Found::Type(F64) => f.write_str("the type f64"),
            Found::Type(_) => f.write_str("the type v128"),
            Found::Float(op) => write!(f, "the float operator {op:#04x}"),
            Found::FloatTruncation(sub) => write!(f, "the float operator 0xfc {sub}"),
            Found::Vector(sub) => write!(f, "the vector operator 0xfd {sub}"),
            Found::Atomic(sub) => write!(f, "the atomic operator 0xfe {sub}"),
        }
    }
}

/// THE ONE-BYTE OPERATORS OF FLOATS, BY THEIR NUMBERS: every operator that
/// takes or gives an f32 or an f64. The loads (0x2A, 0x2B), the stores
/// (0x38, 0x39), the constants (0x43, 0x44), the comparisons (0x5B to
/// 0x66), the arithmetic (0x8B to 0xA6), and the conversions from a float
/// and to one (0xA8 to 0xAB, 0xAE to 0xBF; 0xA7, 0xAC and 0xAD are of
/// integers alone).
pub(crate) fn is_float_operator(op: u8) -> bool {
    matches!(
        op,
        0x2a | 0x2b
            | 0x38
            | 0x39
            | 0x43
            | 0x44
            | 0x5b..=0x66
            | 0x8b..=0xa6
            | 0xa8..=0xab
            | 0xae..=0xbf
    )
}

/// The first thing the parser read that the code a claim names may not
/// hold, in the order the parser reads a module: its types, its globals,
/// the locals of every function, then the operators of every function.
#[derive(Default)]
pub(crate) struct Notes(Option<Found>);

impl Notes {
    fn note(&mut self, found: Found) {
        if self.0.is_none() {
            self.0 = Some(found);
        }
    }

    /// A value type was written.
    pub(crate) fn value_type(&mut self, ty: u8) {
        if matches!(ty, F32 | F64 | V128) {
            self.note(Found::Type(ty));
        }
    }

    /// The parameters or the results of a function type were written.
    pub(crate) fn value_types(&mut self, types: &[u8]) {
        for &ty in types {
            self.value_type(ty);
        }
    }

    /// An operator of one byte was read.
    pub(crate) fn operator(&mut self, op: u8) {
        if is_float_operator(op) {
            self.note(Found::Float(op));
        }
    }

    /// One of the eight saturating truncations was read (0xFC, 0 to 7).
    pub(crate) fn truncation(&mut self, sub: u32) {
        self.note(Found::FloatTruncation(sub));
    }

    /// An operator of the prefix 0xFD was read.
    pub(crate) fn vector(&mut self, sub: u32) {
        self.note(Found::Vector(sub));
    }

    /// An operator of the prefix 0xFE was read.
    pub(crate) fn atomic(&mut self, sub: u32) {
        self.note(Found::Atomic(sub));
    }

    pub(crate) fn first(&self) -> Option<Found> {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::super::tables::{self, Scalar};
    use super::*;

    /// THE NUMBERS OF THE RULE ARE THE PARSER'S OWN TABLE'S: a one-byte
    /// operator is of floats exactly if the table made from psizam's
    /// parser says it takes or gives an f32 or an f64, or it is one of the
    /// two constants (which the parser reads by hand, their bytes being
    /// immediates). All 256 bytes are asked.
    #[test]
    fn the_operators_of_floats_are_those_the_parsers_table_gives_a_float() {
        let float = |ty: u8| ty == F32 || ty == F64;
        let mut of_floats = 0;
        for op in 0..=255u8 {
            let by_the_table = match tables::scalar(op) {
                Some(Scalar::Num { pops, push }) => {
                    pops.iter().copied().any(float) || push.is_some_and(float)
                }
                Some(Scalar::Load { ty, .. }) | Some(Scalar::Store { ty, .. }) => float(ty),
                None => op == 0x43 || op == 0x44,
            };
            assert_eq!(is_float_operator(op), by_the_table, "{op:#04x}");
            of_floats += u32::from(by_the_table);
        }
        assert_eq!(of_floats, 2 + 2 + 2 + 12 + 28 + 4 + 18);
    }
}
