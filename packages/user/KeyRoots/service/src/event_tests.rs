//! What the directory declares, and whom it tells that a published key
//! changed, on a test chain. Each test names the fault it is there to
//! catch.

#![cfg(test)]

use crate::*;
use psibase::*;

/// THE SERVICE'S DECLARED SHAPES (its actions with their arguments and
/// results, its tables with their rows and indexes, its history and
/// merkle events) AS THEY WERE BEFORE IT HAD A UI EVENT: the service's
/// schema document, written at the commit before `KeyPublished` was
/// added. A UI event is declared in a document of its own and is no part
/// of this one.
const DECLARED: &str = include_str!("../declared-shapes.json");

// FAULT: adding the UI event (or anything after it) renames or removes an
// action, an argument, a table, a member of a row or an index, or changes
// the type of one: a chain that runs the earlier service could not take
// this one.
// (No chain: the document is made from the service's own declarations.)
#[test]
fn what_was_declared_before_is_declared_unchanged() {
    let now = psio::to_ijson(&create_schema::<Wrapper>());
    assert!(
        now == DECLARED.trim_end(),
        "the service declares another shape than before:\n{now}"
    );
}
