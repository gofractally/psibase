//! What a person is told when an app has sent a transaction in the
//! background: what became of it ([`Acted`]) and the two parts it is told in
//! ([`Told`]). A file of its own, with nothing but these words in it, because
//! the screen draws it (`screen.rs`) and the web terminal's shell is built
//! from that same `screen.rs` (packages/user/Cli/host takes both files by
//! path): the sentences are written once, here. In clpsi it is reached as
//! [`crate::background`], where the rest of the rule is.

/// What became of a transaction an app SENT IN THE BACKGROUND (one that was
/// signed and sent; what is refused before that is not told at all).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acted {
    /// The network applied it.
    Applied,
    /// It was not applied: a service refused it, the account had no fuel
    /// for it, its key was replaced, or the node did not try it.
    NotApplied,
    /// It was sent and no word came of what became of it.
    NoAnswer,
    /// It was sent, and this run of clpsi ended before the network answered.
    RunEnded,
}

/// WHAT A PERSON IS TOLD when an app has sent a transaction in the
/// background (`driver.rs` `acted`), in two parts that are never mixed:
/// CLPSI'S OWN SENTENCE (the app, and what the network made of it), and THE
/// APP'S WORDS for it (what its plugin gave `submit_under`), exactly as
/// given, behind "<app> says: ". It states no fuel: the node's answer to a
/// push does not say what was billed. And it does not say WHY one was not
/// applied: those are a service's words, not clpsi's (the plugin has them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    /// clpsi's own: "<app> sent a background transaction. It was applied."
    pub host: String,
    /// The app's: "<app> says: <its words>".
    pub app_says: String,
}

impl Told {
    pub fn of(app: &str, outcome: Acted, words: &str) -> Told {
        let became = match outcome {
            Acted::Applied => "It was applied.",
            Acted::NotApplied => "It was not applied.",
            Acted::NoAnswer => "No answer: it may still be applied.",
            Acted::RunEnded => "This run ended before the answer: it may still be applied.",
        };
        Told {
            host: format!("{app} sent a background transaction. {became}"),
            app_says: format!("{app} says: {words}"),
        }
    }

    /// THE ONE LINE of it, where there is no screen (a command's run, on its
    /// error stream) and in the developer's log. clpsi's own part comes
    /// first: nothing an app writes stands before it.
    pub fn line(&self) -> String {
        format!("{} {}", self.host, self.app_says)
    }
}
