//! WHAT THE JUDGMENT OF A SETTINGS RECORD READS of psio's description of
//! a type (`PsszPack::SHAPE`), as plain facts of psio: a struct under the
//! derives is a record, may grow unless it says it will not change, and
//! describes its members' types in their order; a `u8` is a leaf named
//! so; an `Option` is optional.
//!
//! A FILE OF ITS OWN, in which nothing is read or written as a settings
//! record. Were psio to describe one of these otherwise, no settings
//! record would build any more, the examples that must not build would
//! go on not building (for another reason), and this test would still
//! run and say which fact changed.

use psio::pssz::{Pssz, PsszPack, Shape, ShapeKind};

#[derive(psio::PsszPack, psio::PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
struct Open {
    v: u8,
    tag: Option<u8>,
}

/// The same, never to change.
#[derive(psio::PsszPack, psio::PsszUnpack)]
#[pssz(max_dynamic_data = 64)]
#[psio(definition_will_not_change)]
struct Closed {
    v: u8,
    tag: Option<u8>,
}

/// What the judgment reads: the kind, whether it will not change, the
/// first member's kind and name, and whether a member after it is
/// optional (with the number of members, which it walks).
fn read(shape: Shape) -> (ShapeKind, bool, usize, ShapeKind, &'static str, bool) {
    (
        shape.kind,
        shape.dwnc,
        shape.children.len(),
        shape.children[0].kind,
        shape.children[0].name,
        shape.children[1].optional,
    )
}

#[test]
fn psios_description_of_a_record_says_what_the_judgment_of_a_settings_record_reads() {
    assert_eq!(
        read(<Open as PsszPack<Pssz>>::SHAPE),
        (ShapeKind::Record, false, 2, ShapeKind::Leaf, "u8", true)
    );
    assert_eq!(
        read(<Closed as PsszPack<Pssz>>::SHAPE),
        (ShapeKind::Record, true, 2, ShapeKind::Leaf, "u8", true)
    );
}
