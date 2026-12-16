Known answers of the library this verifier is written on, copied from its
published crates (https://github.com/pornin/rust-fn-dsa, by Thomas Pornin,
Unlicense), version 0.4.0 as on crates.io.

- `fn_dsa_vrfy_kat_512.txt`: the constants `KAT_512_VK`, `KAT_512_MU` and
  `KAT_512_SIG` of `fn-dsa-vrfy-0.4.0/src/lib.rs` (its test
  `verify_kat_512`), as hex. The signature is over the message "message"
  with the context "context"; `mu` is the message representative.
  (SHA-256 of the .crate file:
  1028459ccd32c695ce0ca44ae5d59ea7046a04bc145004cc1b8aabd91d3457a7)
- `fn_dsa_kat_logn9.txt`: the row for degree 512 (`KAT[7]`) of the table
  `KAT` of `fn-dsa-0.4.0/src/lib.rs` (its test `test_kat`): ten values
  SHA3-256(sk || vk || sig), where the key pair and the signature of vector
  j are made from SHAKE256(09 || j as four bytes, little-endian) as that
  test says. (SHA-256 of the .crate file:
  13662b90285f1d8d0cf7bc600808b036a52802eeadbd9912992bc9a357fbdfd0)

NIST has published no vectors for FN-DSA (there is no standard yet), and the
known answers of the Falcon submission (round 3) are for another message
hashing and signature format: they are not answers for this scheme.
