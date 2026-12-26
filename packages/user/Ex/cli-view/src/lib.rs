//! The exchange on a terminal: `ex`'s `/cli/cli.wasm`.
//!
//! The same view as the exchange's page (packages/user/Ex/ui), in the same
//! words: the markets, one market (its book, its tape, its last price),
//! order entry (limit or market, any price, where it rests), the person's
//! open orders, balances, the pool (enter, exit), a market's margin account
//! (what is borrowed, its cost a day, the collateral, the margin level)
//! and history. What is shown
//! and what each key does is `model` (no terminal in it; tests/screen.rs).
//! Here: the drawing, and the exchange's client plugin behind the model.
//!
//! WHAT IT SHOWS it reads through LIVE QUERIES on its own app's plugin
//! (`queries`), each kept open for as long as the screen that shows it is:
//! each is answered again when what it selects changes, and the view draws
//! the answer. It reads nothing again itself, has no timer and takes no
//! event to read by. WHAT THE PERSON DOES goes to the same plugin as an
//! intent, which signs and sends as it does for the page: the view holds no
//! key, calls no other app, and reaches no node.

pub mod model;
pub mod queries;

#[cfg(feature = "module")]
mod module;
#[cfg(feature = "module")]
pub use module::*;
