//! COUNTING THE PRODUCERS' VOTES ON A HOST THAT ASKED TO PRODUCE
//! (`../../DESIGN.md`, part B). Pure arithmetic: nothing here reads or
//! changes a chain, and NOTHING IN THIS PACKAGE CHANGES A CONSENSUS SET.
//! The count says whether the producers who voted admit the host; adding
//! it to the set stays the producers' own act (`producers.propose` of
//! `Admit(host)`, voted like any decision of theirs).

/// How long the producers have to vote from the moment a host asks.
pub const VOTING_SECONDS: u32 = 7 * 24 * 60 * 60;

/// The fewest votes that decide, of `producers` current producers: the
/// strong quorum of the set, `floor(2n/3) + 1`. PROPOSED, not the owner's
/// words: his rule is "2/3+ of producers who vote", which with no floor
/// lets one voter decide.
pub fn quorum(producers: u32) -> u32 {
    producers * 2 / 3 + 1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Still open: not enough votes yet and the window has not closed.
    Open,
    /// More than two thirds of the producers who voted said yes, and
    /// enough of them voted.
    Admitted,
    /// Enough voted and a third or more of them said no; or the window
    /// closed without enough votes.
    Refused,
}

/// `yes`, `no`: the votes of accounts that are producers NOW (a vote of
/// an account that left the set is not counted). `closed`: the voting
/// window is over.
///
/// A count that can no longer change is decided before the window closes:
/// admitted once the yes votes are more than two thirds of ALL producers
/// (no later vote can undo that), refused once the no votes are a third
/// or more of all producers.
pub fn tally(producers: u32, yes: u32, no: u32, closed: bool) -> Outcome {
    let cast = yes + no;
    if producers == 0 || cast > producers {
        return Outcome::Refused;
    }
    if yes * 3 > producers * 2 {
        return Outcome::Admitted;
    }
    if no * 3 >= producers {
        return Outcome::Refused;
    }
    if !closed {
        return Outcome::Open;
    }
    if cast >= quorum(producers) && yes * 3 > cast * 2 {
        Outcome::Admitted
    } else {
        Outcome::Refused
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Outcome::*;

    #[test]
    fn quorums() {
        assert_eq!([1, 2, 3, 4, 7, 13, 21].map(quorum), [1, 2, 3, 3, 5, 9, 15]);
    }

    #[test]
    fn one_voter_does_not_decide() {
        // 13 producers, one yes, nobody else: open while the window is, refused when it closes.
        assert_eq!(tally(13, 1, 0, false), Open);
        assert_eq!(tally(13, 1, 0, true), Refused);
        // Eight of thirteen all yes: 100% of those who voted, but under the quorum of nine.
        assert_eq!(tally(13, 8, 0, true), Refused);
        // Nine voted, seven yes (78%): admitted at the close, not before.
        assert_eq!(tally(13, 7, 2, false), Open);
        assert_eq!(tally(13, 7, 2, true), Admitted);
        // Nine voted, six yes (exactly two thirds): not MORE than two thirds.
        assert_eq!(tally(13, 6, 3, true), Refused);
    }

    #[test]
    fn decided_early_when_nothing_can_change_it() {
        assert_eq!(tally(13, 9, 0, false), Admitted);
        assert_eq!(tally(13, 8, 0, false), Open);
        // Five of thirteen said no: yes can reach 8 at most, 8 of 13 voting is 62%.
        assert_eq!(tally(13, 0, 5, false), Refused);
        assert_eq!(tally(13, 0, 4, false), Open);
        // One producer: its own yes admits; its no refuses.
        assert_eq!(tally(1, 1, 0, false), Admitted);
        assert_eq!(tally(1, 0, 1, false), Refused);
        assert_eq!(tally(1, 0, 0, true), Refused);
        // Three: two yes is exactly two thirds of all, so the third decides.
        assert_eq!(tally(3, 2, 0, false), Open);
        assert_eq!(tally(3, 2, 1, false), Refused);
        assert_eq!(tally(3, 3, 0, false), Admitted);
        assert_eq!(tally(3, 2, 0, true), Refused);
        // Four (BFT f=1): three yes of four is 75%.
        assert_eq!(tally(4, 3, 0, false), Admitted);
        assert_eq!(tally(4, 2, 1, true), Refused);
    }

    #[test]
    fn nonsense_is_refused() {
        assert_eq!(tally(0, 0, 0, false), Refused);
        assert_eq!(tally(3, 3, 1, false), Refused);
    }
}
