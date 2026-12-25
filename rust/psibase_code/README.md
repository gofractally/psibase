# What stored code is on a psibase chain

Code is stored as one complete Brotli stream (RFC 7932) whose uploader states what it
inflates to. This crate is the one reading of such a stream: both nodes and every tool use
it, so they agree on what is code. The rule is `doc/consensus/claims.md`, section 5; the
vectors are `doc/consensus/vectors/stored-code.json`.

The decoder's version is pinned exactly: it is part of the chain's rules.
