# P-384 keys

A key type for your account. Your transactions are signed with a key on
the P-384 curve (ECDSA, secp384r1), a larger curve than the 256-bit
curves accounts use otherwise.

## What changes

- **Only the key type.** The account keeps the same root secret. The
  P-384 key is made from it, as a key of any other type is.
- **Signatures are larger.** A P-384 signature is 96 bytes where a
  256-bit one is 64, and the key is 49 bytes where a 256-bit one is 33.
  A transaction is that much larger, so it costs a little more.

## What it is made of

The `verify-384` service checks the signatures on the chain. The signer
module listed with it, `signer.wasm`, makes them. Before a module is
given a secret it is checked against known answers. Those come with
your wallet and tools, not with this listing.
