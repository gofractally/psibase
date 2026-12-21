//! A tie's two sides: what each of the two accounts says for itself.
//!
//! A side is three things, each its own account's alone to set: the good
//! will it extends the other (a limit), what it keeps of a favor it passes
//! on toward the other (millionths), and whether it passes favors on
//! toward the other at all.
//!
//! A tie is made by ONE of the two (the first `set_line` between them, or
//! an invite, which is the inviter's act). The other's side is then NOT
//! YET SET: it extends nothing, keeps nothing and passes nothing on, and
//! it stays so until that account sets it. So nobody passes a favor on
//! over a tie they have not set their own side of.

/// Whether a side of a tie says anything: it extends good will, keeps a
/// part of what it passes on, or passes favors on. A side that does none
/// of the three is not yet set (or was set to exactly that: the two are
/// the same side).
///
/// For a view, which opens the form for a side that is not yet set on a
/// new tie's defaults instead of on what the side says. The service does
/// not ask this: it reads each of the three where it matters.
pub const fn side_is_set(limit: u64, fee_ppm: u32, forwarding: bool) -> bool {
    limit != 0 || fee_ppm != 0 || forwarding
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_is_set_when_it_extends_keeps_or_passes_on() {
        // The other side of a new tie, as the service makes it.
        assert!(!side_is_set(0, 0, false));
        // Any one of the three is a side that was set.
        assert!(side_is_set(1, 0, false));
        assert!(side_is_set(0, 1, false));
        assert!(side_is_set(0, 0, true));
        assert!(side_is_set(u64::MAX, 1_000_000, true));
        // Good will that was ended, while favors are still passed on: set.
        assert!(side_is_set(0, 2_500, true));
    }
}
