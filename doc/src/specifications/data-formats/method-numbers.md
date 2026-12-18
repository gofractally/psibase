# Method numbers

An action or event has an eight-byte `MethodNumber`. Psibase stores that number little-endian in PSSZ and big-endian in a key. Use the [PSIO method codec](https://github.com/gofractally/psio/blob/ca8e32876bd6044775022ef3b1fd70c2ba572339/conformance/methods.md) for dispatch, JSON, schema lookups and transaction construction.

Write clear method names. ASCII case folds to lowercase. Every digit and underscore survives, so `closeP2P` displays as `closep2p` and `read_v2` remains distinct from `readqvi`. An identifier contains 1 to 256 ASCII letters, digits and underscores. Zero and empty text represent an absent method. Reject malformed input when a method is required.

Most names compress to 63 bits. The high bit marks a XXH64 (xxHash, seed 0) of the full lowercase name when it does not fit. In this case a decoder with no schema prints `#` followed by 13 lower-case base32 characters (`a-z`, `2-7`; the number big-endian, the first character its top 4 bits) of the complete ID. Hash literals round trip. A service schema can supply the declared spelling.

For constants use `"getAccount"_m` in C++ or `MethodNumber::from_name("getAccount")` in Rust. For a JavaScript client use PSIO's `methodToNumber` and `numberToMethod` with bigint. Keep method IDs distinct within each lookup scope. Reject declarations with duplicate IDs, even if the source spellings differ.

The method model is independent of account numbers. Changing the model changes IDs in actions, signatures, events, permission checks and state. Rebuild the chain and clients together. Existing numeric data requires a coordinated migration or a fresh genesis.
