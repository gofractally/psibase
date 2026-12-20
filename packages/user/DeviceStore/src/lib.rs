//! A PLUGIN'S SEALED STORE ON THE DEVICE.
//!
//! What a client plugin keeps on the device between sessions (letters it
//! opened, parts it read), where whoever has the disk reads ciphertext
//! and learns nothing but how many rows there are.
//!
//! - [`secret`]: the store secret, 32 random bytes that the user's vault
//!   seals for this app and this account (`host::app_seal`). One vault
//!   opening per plugin start; the secret is then only in memory. A sealed
//!   secret that no longer opens starts the store over.
//! - [`seal`]: a row sealed under the secret for its place (AES-256-GCM,
//!   a key per place, the place as AAD), and the 16 bytes a row is kept
//!   under. No host here.
//! - [`rows`]: sealed rows in the host's persistent tables.
//! - [`parts`]: a file that only grows, kept as parts, of which only the
//!   last is ever stored again and a reader fetches only what changed.
//!   No host and no key here.
//!
//! NOT HERE: what the rows hold. That is the app's.

pub mod parts;
pub mod rand;
pub mod rows;
pub mod seal;
pub mod secret;

pub use secret::Secret;
