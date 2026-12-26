# What stored code is on a psibase chain

Code is stored as one complete Brotli stream (RFC 7932) whose uploader states what it
inflates to. This crate is the one reading of such a stream: both nodes and every tool use
it, so they agree on what is code. The rule is `doc/consensus/claims.md`, section 5; the
vectors are `doc/consensus/vectors/stored-code.json`.

The decoder's version is pinned exactly: it is part of the chain's rules.

Who runs it: the two native node programs (the one written in C++ through
`rust/psibase_code_c`) and native tools. No service decides what code is: `setcode`
compares hashes and sizes, and the node checks the stream. (A Rust service can use this
crate, being of the same language; none needs its decoder, and a wasm's linker leaves out
what is not called.) A Rust wasm that has to form code inside a transaction uses
`code_not_compressed` here, which is a few lines and no compressor; C++ that runs as a wasm
writes the same few lines in C++ and is held to the same vectors (`notCompressed`). No
wasm links code of the other language.
