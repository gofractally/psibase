# Rust support for Psibase name types

[Psibase](https://about.psibase.io) stores account numbers in 64 bits.
Use `account_number_from_str` and `account_number_to_string` for raw
conversion, or `AccountNumber` in the [psibase crate](https://docs.rs/psibase).
PSIO handles method names separately.

Primary names are 1–24 lowercase ASCII letters or digits, with single
hyphens allowed between characters. A numbered subaccount appends `+1`
through `+255`. The low byte holds the subaccount number.

An arithmetic code that fits in 55 bits can be read back directly. Otherwise
bit 63 is set and those 55 bits hold the low bits of XXH64 (xxHash, seed 0). Without the
account table, hashed IDs print as `#` and 13 lower-case base32 characters (a-z, 2-7) of the
tagged primary ID, with the usual subaccount suffix. This diagnostic form
is accepted as an ID. Register a new account with the original spelling.
The account row stores that spelling using `pack_account_name`, a lossless
base-38 value whose numeric order matches ASCII lexicographic order.
