//! Host-only model of the paper design "Exchange: margin, lending and
//! liquidation in constant time" (gofractally/psibase#2508). Exact integers;
//! nothing here is the Exchange service and nothing here runs on chain.
pub mod model;
pub mod params;
pub mod wide;
pub mod text;
pub mod check;
pub mod gen;
pub mod record;
pub mod settings;
