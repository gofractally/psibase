//! Host-only model of the paper design "Exchange: margin, lending and
//! liquidation in constant time" (gofractally/psibase#2508). Exact integers;
//! nothing here is the Exchange service and nothing here runs on chain.
//!
//! - `model`: one market: relay, book, band, debt pool, ratio levels, the
//!   batch, the time step. `params`: every number and every unconfirmed
//!   rule, as a field. `settings`: the named switch settings.
//! - `dirfee`: the directional fee of note section 13: integer logarithm,
//!   averages, the fee bands. Off by default.
//! - Redemption of relay equity is rate limited (note section 16, the
//!   default): one moment a day, at most 5% of the pool's shares, pro rata
//!   from one pending pool paid through an index (`model::RedeemQueue`), the
//!   rest carried over; a deposit first nets pending requests. The 24-hour
//!   form is the setting `redemption-24h-notice`. A debt limit against relay
//!   equity is part of the default (`Params::debt_limit_ppm`).
//!   Measured in tests/redemption*.rs and tests/debt_limit.rs.
//! - RULES REVISION 4 (notes/exchange-rules-r4.md) is the default
//!   (`Params::r4`, code in `model/r4.rs`): the lender lock, the edge, the
//!   trigger by depth at the average, minimum cover with exact ratios, the
//!   penalty, level capacity, the relay's discipline (speed limit, no
//!   chase, a surcharge with no free leg), the sig-bits price grid, and
//!   redemption paid continuously. Revision 3 is the setting `r3-default`;
//!   one moment a day is `redemption-daily-moment`. Tests: tests/r4_*.rs;
//!   results: findings/r4-*.txt.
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
