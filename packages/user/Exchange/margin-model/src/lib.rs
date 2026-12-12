//! Host-only model of the paper design "Exchange: margin, lending and
//! liquidation in constant time" (gofractally/psibase#2508). Exact integers;
//! nothing here is the Exchange service and nothing here runs on chain.
//!
//! - `model`: one market: relay, book, band, debt pool, ratio levels, the
//!   batch, the time step. `params`: every number and every unconfirmed
//!   rule, as a field. `settings`: the named switch settings.
//! - `dirfee`: the directional fee of note section 13: integer logarithm,
//!   averages, the fee bands. Off by default.
//! - `check`: S1 to S4 and the model's own rules, after every action.
//! - `gen`: random runs from a seed, shrinking. `text`: actions as lines.
//! - `record`: recorded runs for the page (the only floats).
//!
//! Commands (the host target must be named because packages/.cargo makes
//! wasm the default; `scripts/cargo-host.sh` does it):
//!
//!     scripts/cargo-host.sh test                         # everything; writes findings/
//!     scripts/cargo-host.sh run --release --bin record   # runs/*.json
//!     python3 scripts/inline-runs.py                     # page/market.html
//!     scripts/cargo-host.sh run --release --bin replay -- findings/<file>.txt
//!     node scripts/check-page.mjs                        # screenshots of the page
pub mod model;
pub mod params;
pub mod wide;
pub mod text;
pub mod check;
pub mod gen;
pub mod record;
pub mod settings;
pub mod dirfee;
pub mod sim;
