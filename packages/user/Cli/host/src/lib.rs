//! The web terminal's shell: what `clpsi` is around its views, for a page.
//!
//! The page at `cli.<network>` runs each app's terminal view, THE SAME
//! `/cli/cli.wasm` file `clpsi` loads, as a wasm module of its own. This
//! module is what stands between them and the page:
//!
//! - [`screen`] is `rust/clpsi/src/screen.rs` ITSELF (included by path, not
//!   copied): clpsi's frame around a view's region, the reserved colour,
//!   what the bars say. What the two clients draw around a view cannot
//!   drift apart.
//! - [`shell`] is the terminal's session, as `tui.rs`'s `App` is for clpsi:
//!   the landing page, the home key, Esc, the pointer, which view is in
//!   front, and the routing of what views send (`views.rs` there). It is a
//!   port, not the same code: clpsi's is written against its native driver.
//! - [`paint`] turns the composed grid into the escape sequences a
//!   terminal (xterm.js) is written.
//!
//! A view's request to its app's plugin leaves here as JSON (the page's
//! frame of the supervisor takes JSON, as from any page) and its answer
//! comes back as JSON: [`reflect`] converts by the plugin's
//! own schema, the same code the broker converts with.
//!
//! No key, no token and no session is here or in the page: who is signed
//! in is what the supervisor's frame says, and a transaction is signed
//! where every page's is.

/// The types of clpsi's that its screen draws from. clpsi's own are in its
/// native driver and its event socket; these have the same names and the
/// members the screen reads, so that `screen.rs` compiles here as it is.
pub mod driver {
    /// AN ANSWER THAT AN APP'S PLUGIN WAS GIVEN UNDER THE BLOCK IT WAS ASKED
    /// FOR, which clpsi's title bar says as "not live" with the block the
    /// answer is of. clpsi's driver makes every read of a plugin itself
    /// and judges its answer (`rust/clpsi/src/driver.rs`, `judged`). THIS
    /// SHELL MAKES NO READ AND IS TOLD OF NO ANSWER'S BLOCK: under a page
    /// the supervisor's frame reads for the plugins, judges the answers
    /// itself, and tells the page one thing of each plugin, how its
    /// connection stands (`Shell::state`). So none is ever made here (the
    /// shell's bar says of a connection what that frame said, and nothing
    /// it was not told: `Shell::connection`); the type is what the
    /// screen's code is written against.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Behind {
        /// The block the read was made for.
        pub asked: u32,
        /// The block the answer that was given is of.
        pub answered: u32,
    }

    /// A question only the client asks. The web terminal asks none yet
    /// (the browser's host declines what would need one), so none is ever
    /// made here; the type is what the screen's code is written against.
    #[derive(Debug, Clone)]
    pub struct Question {
        pub app: String,
        pub title: String,
        pub lines: Vec<String>,
        pub kind: QuestionKind,
    }

    #[derive(Debug, Clone)]
    pub enum QuestionKind {
        Ask { call: u64, choices: Vec<String> },
        Sign { call: u64 },
        Passphrase { call: u64 },
    }

    impl Question {
        pub fn choices(&self) -> Vec<String> {
            match &self.kind {
                QuestionKind::Ask { choices, .. } => choices.clone(),
                QuestionKind::Sign { .. } => {
                    vec!["Sign and send".to_string(), "Cancel".to_string()]
                }
                QuestionKind::Passphrase { .. } => vec![],
            }
        }
        pub fn is_chooser(&self) -> bool {
            false
        }
        pub fn is_secret(&self) -> bool {
            matches!(self.kind, QuestionKind::Passphrase { .. })
        }
    }
}

pub mod events {
    /// How current what is shown is: clpsi's own words for its title bar.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Connection {
        Quiet,
        Connecting,
        Live,
        Reconnecting(String),
        NotLive(String),
    }
}

/// `rust/clpsi/src/told.rs` ITSELF (by path): what a person is told of a
/// transaction an app sent in the background, which [`screen`] draws on the
/// bars. clpsi reaches it as `crate::background`, so it has that name here
/// too. This shell never has one to draw: under Home such a transaction is
/// told by Home's own notice, to the person and not to a page.
#[path = "../../../../../rust/clpsi/src/told.rs"]
pub mod told;
pub mod background {
    pub use crate::told::{Acted, Told};
}

#[path = "../../../../../rust/clpsi/src/screen.rs"]
pub mod screen;

/// `rust/psibase_broker/src/reflect.rs` ITSELF: a module's schema read
/// back, JSON to packed and back; the code the broker converts with. By
/// path and not as the crate: built for wasm32, that crate IS
/// `supervisor.wasm` (the whole broker behind its C interface, whose
/// exports would be this module's too).
#[path = "../../../../../rust/psibase_broker/src/reflect.rs"]
#[allow(dead_code)]
pub mod reflect;

pub mod paint;
pub mod shell;

#[cfg(target_arch = "wasm32")]
mod wasm;
