# psinode-prover: notes

Task T21 of `doc/rust-node-port-plan.md` (provers and keys). This file says
what exists, the formats and rules with their C++ sources, how to rerun the
checks, what was compared with the C++ and how, what differs, and what was
not verified. "Verified" always means "compared with what the reference
binaries did" (`/Users/dlarimer/psibase-cpp-reference`: `psinode` 0.29.0,
`rust/release/psibase`), run in place and never written to.

## What exists

| Where | C++ | What |
|---|---|---|
| `src/prover.rs` | `Prover.hpp`, `Prover.cpp`, `VerifyProver.{hpp,cpp}`, `answersFor` and `checkVerifier` of `OpenSSLProver.cpp` | the `Prover` trait; `CompoundProver`, `FixedProver`, `CheckedProver`, `VerifyProver`; the trait `ProofVerifier` that the execution layer implements |
| `src/software.rs` | `OpenSSLProver.{hpp,cpp}`; the `--key` validator, `programs/psinode/main.cpp:304-345` | `SoftwareProver` (alias `OpenSSLProver`), `prover_from_key_option` |
| `src/keys.rs`, `src/pem.rs`, `src/der.rs` | what OpenSSL does for the C++ (`i2d_PUBKEY`, `i2d_PrivateKey`, `d2i_AutoPrivateKey`, `EVP_DigestSign`, `der2compact`, `normalizeSignature`); `common/src/pem.cpp` | `PrivateKey`: generate, read, write, sign; `verify`; `fingerprint` |
| `src/pkcs11_uri.rs` | `pkcs11.cpp:896-1289` | RFC 7512 URIs: `Uri::parse`, `matches_*`, `make_uri` |
| `src/pkcs11.rs` (feature `pkcs11`) | `PKCS11Prover.{hpp,cpp}`, the part of `pkcs11.{hpp,cpp}` it uses | `Pkcs11Library`, `Pkcs11Session`, `PKCS11Prover`, `load_pkcs11_keys` |
| `src/secrets.rs` | `Secrets.{hpp,cpp}`; `pkcs11TokenKey`, `UnlockKeyringRow` of `main.cpp` | the secrets file |
| `src/bin/prover_tool.rs` | — | a command line over all of it, for the differential check |
| `capture/prover_check.py` | — | the differential check against the C++ binaries |
| `fixtures/` | — | what one run of the check recorded |
| `tests/` | — | the tests that run without a node |

Not here, and where it belongs: the key endpoints (`/native/admin/keys`,
`/keys/devices`, `/keys/unlock`, `/keys/lock`; `main.cpp:2145-2353`) are HTTP
handlers of the node (plan T19); they call what is here. The PKCS #11
session bookkeeping of `run()` (`PKCS11SessionManager`, `setPKCS11Libs`,
`main.cpp:1752-1880`) belongs to the node's run loop.

## Formats and rules

### Key types and verifiers (`common/include/psibase/verifier.hpp`)

Two curves. secp256k1 ("K1") is verified by `verify-k1`; P-256 ("R1") by
`verify-r1` (the default) or `verify-br1` (a second implementation an
account may choose). The table and the functions are `psibase::verifier`
(`rust/psibase/src/verifier.rs`); this crate uses them and does not repeat
them.

### Public key, the `rawData` of a claim

The DER SubjectPublicKeyInfo, exactly as `verifier.hpp:91-118` recognizes
it: `30 len { 30 len { OID id-ecPublicKey, OID curve }, 03 len 00 point }`,
the point compressed (33 bytes) or uncompressed (65).

**The form of the point is part of the key's identity.** A claim is compared
with the key an account or producer registered byte for byte.

* A key the node generates is compressed (`generateKey` calls
  `setCompressedKey`). Verified: 3 node-generated keys.
* A key that is read keeps the form of the point in the file, and is
  uncompressed if the file has no point (`d2i_AutoPrivateKey`). Verified:
  12 files this crate wrote (PKCS #8 and SEC1, both forms, three verifiers)
  loaded by the node, which answered the claim this crate computes; and the
  no-point encodings below.
* A WIF key has the form its string asks for (`OpenSSLProver(const
  WifKey&)`). Verified: `psinode -k <WIF>` for a `K...`/`L...` and a `5...`
  string, and `wif-vectors.json`.

### Private key

| Form | Bytes | C++ | Verified |
|---|---|---|---|
| in the node's config file, `key = {"service":"verify-k1","rawData":"<hex>"}` | SEC1 `ECPrivateKey { 1, secret[32], [0] curve OID, [1] BIT STRING point }` | `i2d_PrivateKey` (`OpenSSLProver::get(vector<ClaimKey>&)`), written by `main.cpp:2222-2240` | the node wrote 15 such lines (3 keys it generated, 12 it was given); this crate reads each to the claim the node answered and writes the same text back |
| key file | PKCS #8 `PrivateKeyInfo { 0, { id-ecPublicKey, curve }, OCTET STRING ECPrivateKey { 1, secret, [1] point } }`, DER or PEM | `d2i_AutoPrivateKey` reads it | byte-identical with `openssl genpkey` / `openssl pkey` (8 keys, both curves), and with `psibase key generate --pem` (4) |
| key file, older | SEC1 PEM `EC PRIVATE KEY` | `d2i_AutoPrivateKey` | read: 8 files of `openssl ec` |
| `--key`, one line | WIF (secp256k1 only), `common/include/psibase/wif.hpp` | `OpenSSLProver(const WifKey&)` | `wif-vectors.json`, `psibase key generate`, `psibase key show --private` |

The hex of `rawData` in JSON is upper case, in both implementations (PSIO).
In the config file the JSON is escaped (`\"`), because that is what the
config file editor does to a value with quotes.

PEM is `common/src/pem.cpp`'s (RFC 7468, lines of 64). The files this crate
writes are byte-identical to what `psibase key show` prints for the same
key (12 keys).

### Signature

ECDSA over the SHA-256 of the data, as 64 bytes `r ‖ s`, each 32 bytes
big-endian, with s ≤ n/2 (`OpenSSLProver::prove`: `EVP_DigestSign` with
`EVP_sha256()`, `der2compact`, `normalizeSignature`). The verify services
accept nothing else: no DER, no high s, no other length
(`packages/system/VerifyK1/src/VerifyK1.cpp`, `VerifyR1`, `VerifyBr1`).

**Determinism.** OpenSSL draws a random nonce: the same key and message give
a different signature every time (observed with `openssl dgst -sign`, and it
is what the C++ node does). This crate uses the deterministic nonce of
RFC 6979 (the `k256` and `p256` crates): the same key and message give the
same signature, which is tested against the RFC's vectors (A.2.5, P-256 /
SHA-256) and the usual secp256k1 vector. So signatures of the two
implementations are never byte-identical, and the test is verification both
ways. Either is a valid ECDSA signature; nothing on the chain depends on
which nonce a signer chose.

### What a prover answers for (`answersFor`)

A prover holds a key under the service it was loaded for. It signs for a
claim whose `rawData` is its public key and whose service is that service
*or any other verifier allowed for the key*: a producer that registers its
P-256 key under `verify-br1` needs no new key. Verified: the node produced
blocks under a `verify-br1` claim with keys loaded for `verify-br1`, and
`tests/provers.rs` checks the rule itself.

### `--key` (`main.cpp:304-345`)

A value that starts with `{` is a `ClaimKey` JSON; one that looks like WIF
is WIF; anything else is refused with "Not implemented: Key must be a
ClaimKey object or a secp256k1 private key in WIF". The texts of the
refusals are the C++ ones (PSIO's included, for a JSON value that does not
read) except where the C++ text comes from OpenSSL (below).

### PKCS #11 (`PKCS11Prover.cpp`)

* The node's keys on a token are the `CKO_PRIVATE_KEY` objects with
  `CKA_KEY_TYPE = CKK_EC` and `CKA_LABEL = "psibase block signing key"`.
* The public key of one is the `CKO_PUBLIC_KEY` object with the same
  `CKA_ID`: `CKA_EC_PARAMS` (the curve OID) and `CKA_EC_POINT` (a DER OCTET
  STRING holding the point). The claim has the point in the form the token
  stores it (SoftHSM: uncompressed).
* A key found on a token is loaded for the *default* verifier of its type
  (`loadPKCS11Keys`); so a key the node generated "for `verify-br1`" on a
  token is listed under `verify-r1` after a restart. Both implementations
  do this.
* Signing: `CKM_ECDSA_SHA256` if the key (`CKA_ALLOWED_MECHANISMS`) or else
  the token has it, otherwise `CKM_ECDSA` over a SHA-256 computed by the
  prover. The token's `r ‖ s` is brought to low s.
* A new key is made on the token with `CKM_EC_KEY_PAIR_GEN` and a random
  8-byte `CKA_ID`; a key that is given is stored as two objects with the
  SHA-256 of its SubjectPublicKeyInfo as `CKA_ID` (`storeEcKey`).
* A token is named by `pkcs11:token=<label>;manufacturer=<id>;model=<model>;
  serial=<serial>` (`makeURI`), percent-encoded as `makePStr` does. That
  string is the device id of the admin API and the key of the token's PIN
  in the secrets file.

### The secrets file (`Secrets.cpp`)

`<database>/secrets`:

```
00 cf 88 's'  01 00 00 00            magic, version
salt[16]  logN u32le  r u32le  p u32le   scrypt (new files: 14, 8, 1)
iv[12]                               u32le 0 ‖ u64le counter
AES-256-GCM(pssz(Vec<{key: bytes, value: bytes}>))
tag[16]
```

Key: `scrypt(passphrase, salt, 2^logN, r, p)`, 32 bytes. Additional
authenticated data: the first 36 bytes. Every open draws a new salt for what
it will write and starts the counter at 0. No passphrase and no file: the
secrets live in memory only. The passphrase is the contents of
`--passphrase-file` without trailing newlines, or `PSIBASE_PASSPHRASE`.

The node stores one kind of entry: key `to_key((0u16, 0u8, <token URI>))`,
value `pssz(UnlockKeyringRow{device, pin})`.

## How to run

All commands from `rust/node`.

```sh
# The tests, with the recorded data (no node, no network):
perl -e 'alarm 900; exec @ARGV' cargo test -p psinode-prover
perl -e 'alarm 900; exec @ARGV' cargo test -p psinode-prover --features pkcs11   # also builds the PKCS #11 prover
cargo clippy --no-deps -p psinode-prover --all-targets --features pkcs11

# The PKCS #11 prover against a SoftHSM token of its own (not run unless asked):
PSINODE_PROVER_SOFTHSM_MODULE=/opt/homebrew/lib/softhsm/libsofthsm2.so \
  perl -e 'alarm 600; exec @ARGV' cargo test -p psinode-prover --features pkcs11 --test softhsm

# The differential check against the C++ binaries (about 4 minutes).
# Needs: the build tree; Python 3 with `requests`; `openssl` and SoftHSM 2
# (`softhsm2-util`, libsofthsm2.so) for the parts that use them.
cargo build -p psinode-prover --features pkcs11 -p psinode-difftest
perl -e 'alarm 880; exec @ARGV' python3 psinode-prover/capture/prover_check.py \
    --build /Users/dlarimer/psibase-cpp-reference --out /tmp/psinode-rs-prover-out

# Refresh the stored fixtures from that run:
cp /tmp/psinode-rs-prover-out/{keys.json,prover-check.json} psinode-prover/fixtures/
target/debug/p2p-dump reduce /tmp/psinode-rs-prover-out/tap-a.p2pcap \
    psinode-prover/fixtures/tap-a.reduced.p2pcap.gz --max 65536
```

A refresh from the Rust node (`--psinode-rs <psinode-rs> --tools <dir>
--scenario main`, last made 2026-12-17) replaces `keys.json` and the tap
only: `fixtures/prover-check.json` stays the record of the C++ run of
2026-12-02, which `tests/cpp_keys.rs` reads (the four encodings the C++ node
took and this crate refuses). On the Rust node the key made for `verify-r1`
is the vault's block-signing key (`psinode/src/producer.rs`, `new_key`): it
has no config line and its public key is not compressed, so the script makes
no config line or compressed-point check for it and records a note, and
`keys.json` has 14 `config_vectors`, 2 of them node generated.

(`cargo clippy -p ...` without `--no-deps` also lints the `psibase` crate,
which has lints of its own that are errors; it is not this crate's.)

`cargo test -p psinode-prover` rebuilds `prover-tool` without the `pkcs11`
feature; build with the feature again before running the check, or its
SoftHSM part fails ("built without the pkcs11 feature").

The check makes a new `/tmp/psinode-rs-prover-*` directory, starts nodes
that listen only on unix sockets inside it, kills every child by PID, and
fails if a process naming the directory is left. It gives its nodes
`http-timeout = 120` instead of the harness's 4: on a busy machine `psibase
boot` did not get its next transaction out in 4 s and the boot failed
(observed twice, with a load average above 100).

## Results (run of 2026-12-02, recorded in `fixtures/prover-check.json`)

330 checks passed, 0 failed, 24 notes.

**Signatures a node made, verified in Rust** (`tests/node_signatures.rs`; the recordings are of the Rust node since 2026-12-09, of the C++ node before: the numbers below are of the C++ run):

| Source | Count |
|---|---|
| Fixtures of `psinode-difftest` (K1 only): signed blocks / state checksums / snapshot signatures | 522 / 817 / 2 |
| This crate's capture, signed blocks: 9 producer keys in turn (node-generated for `verify-k1`, `verify-r1`, `verify-br1`; Rust-made K1 and R1, compressed and uncompressed, R1 under both verifiers) | 70, each under exactly one of the node's keys, at least 6 per key |
| This crate's capture, state checksums, by kind of claim (K1 / R1 / BR1, compressed / uncompressed) | 69, at least 6 per kind |
| `openssl dgst -sha256 -sign`, both curves | 8 |
| SoftHSM signatures through the Rust PKCS #11 prover, 4 token keys | 4 |

**Signatures made by Rust, verified by C++** (the verify services, wasm, in
the C++ node; a transaction of an account whose `auth-sig` key is the Rust
key):

| What | Count |
|---|---|
| Transactions signed by `SoftwareProver` and applied: K1 compressed, K1 uncompressed, R1 compressed, R1 uncompressed under `verify-r1`, the same two under `verify-br1`; 5 each | 30 of 30 |
| The same with a corrupted proof, refused by the node (and by `verify` here): a flipped bit in r; a flipped bit in s; the high-S twin (n − s, a valid ECDSA signature); a signature over other data; 63 bytes; 64 zero bytes; 6 keys each | 36 of 36 |
| A valid signature with the other encoding of the public key in the claim: refused (the claim is not the account's key) | 6 of 6 |
| A claim naming the other P-256 verifier than the one the account stored: refused | 4 of 4 |
| Transactions signed on a SoftHSM token through `PKCS11Prover` and applied (3 keys the node made on the token, 2 this crate made) / with a flipped bit, refused | 5 of 5 / 5 of 5 |
| `openssl dgst -verify` of Rust signatures | 8 of 8 |

**Key formats**: the tables above. In counts: 148 comparisons with the
`psibase` and `openssl` command lines, all equal; 12 Rust-written keys
loaded by the node with the expected claim and config line; 3
node-generated keys read by Rust.

**Secrets file**: written by the node, read here (the unlock row is the
expected bytes; a wrong passphrase is refused); written here, read by the
node (it unlocks the token with the PIN at start); the node removes the row
on lock and this crate reads the file it rewrote. Once each.

**PKCS #11** (SoftHSM 2.7.0): the token URI is the same text; the node's 4
token keys (3 generated, 1 imported from a Rust key file) are found here
with the same claims; 3 keys made here (2 generated, 1 imported) are found
by the node after a restart.

## What differs from the C++

1. **Keys the C++ node loads and this crate refuses** (4 of the 17 unusual
   encodings tried; the other 13 agree, accept or refuse, with the same
   claim; `tests/cpp_keys.rs` holds the library to this):
   * *A private key file whose embedded public key belongs to another
     private key* (PKCS #8 or SEC1). OpenSSL takes the embedded point as the
     public key without comparing. The node then holds a prover whose claim
     is for a key it cannot sign for: every signature it makes fails
     verification. Refused here with a clear text. If a deployment has such
     a file, the Rust node will say so at start where the C++ node would
     silently produce invalid blocks.
   * *A hybrid point* (`06`/`07 ‖ X ‖ Y`). OpenSSL keeps it; the claim then
     has a point encoding that every verify service refuses. Refused here.
   * *Trailing bytes after the DER.* OpenSSL reads a prefix. Refused here.
   These are decisions, not accidents; reversing any of them is a few lines
   in `keys.rs`.
2. **The nonce** (above): deterministic here, random in OpenSSL.
3. **Error texts** where the C++ text is OpenSSL's ("openssl error:
   error:1E08010C:DECODER routines::unsupported"): this crate has its own
   words ("invalid key: ..."). The texts
   the node itself writes are the same ("Unsupported public key", "<service>
   does not verify this kind of key", "Unsupported verify service: ...",
   "No key found for <claim JSON>", the `--key` refusals, the PKCS #11 URI
   errors, the secrets file errors).
4. **`CompoundProver` is behind a lock.** The C++ shares one between the
   signing code and the HTTP handlers and relies on both running on the
   chain thread.
5. **`C_Initialize`**: `cryptoki` passes `CKF_OS_LOCKING_OK`; the C++
   passes no flags.
6. **BER**: OpenSSL accepts some non-DER encodings (indefinite lengths,
   non-minimal lengths). This crate reads DER only. Not probed beyond the
   17 cases.

## Decisions made without the owner

* **Pure Rust crypto, no OpenSSL**: `k256` 0.13.4 and `p256` 0.13.2 (both
  on `ecdsa` 0.16.9, `sha2` 0.10.8), pinned exactly; `aes-gcm` 0.10.3 and
  `scrypt` 0.11.0 for the secrets file; `cryptoki` 0.6.2 for PKCS #11.
  All but `scrypt` (and its dependency `salsa20` 0.10.2) were already in the
  workspace lock file. Everything observable was compared with OpenSSL
  through the node and the command lines, and is equal; nothing needed
  linking it.
* **DER and PEM are written out by hand** (`der.rs`, `pem.rs`, about 250
  lines) instead of the `pkcs8` / `sec1` / `spki` crates: the bytes are
  compared with OpenSSL's, and what is accepted is a recorded decision.
* **`SoftwareProver`** is the name; `OpenSSLProver` is an alias for readers
  of the C++.
* **`VerifyProver` is generic over a `ProofVerifier`**, the one function of
  `TransactionContext` it needs (`execVerifyProof`). The execution layer
  (plan T12) implements it for a block context. `NativeEcdsaVerifier` is a
  stand-in for tests that checks signatures natively with the rules of the
  three services; a node must not use it (the services are chain state and
  can be replaced).
* **The secrets file refuses scrypt parameters OpenSSL refuses** (N not
  above what 1025 MiB allows, r and p not 0, ...), so that a file one
  implementation reads the other reads. Checked against `openssl kdf` of
  OpenSSL 3.6.3 for 9 parameter sets, and the derived key for one.
* **A workaround for `cryptoki` 0.6.2**: it reads an empty
  `CKA_ALLOWED_MECHANISMS` value through a misaligned empty slice
  (`object.rs:874`), which a debug build stops at ("unsafe precondition(s)
  violated"). SoftHSM returns that attribute empty. The prover asks for the
  attribute's size first and does not read an empty one.

## Found in the reference tools (nothing changed)

* **`psibase` (the command line) does not read a P-256 private key file
  whose public point is compressed** ("Error: InconsistentComponents", from
  `ring`), whether this crate or `openssl pkey -ec_conv_form compressed`
  wrote it (the two files are identical). The node reads such a file. An
  operator who exports the key the node generated (compressed) cannot sign
  with it from the command line.
* **`push_transaction?wait_for=applied` (`block` since
  gofractally/psibase#2419) answers a second push of the same
  transaction with the outcome of the first**, whatever its proofs: two
  pushes of the same action in the same second with the same TaPoS are the
  same transaction id. A test that pushes a corrupted signature right after
  a good one sees "applied". (The check gives every transaction its own
  expiration.) Not a hole (nothing is applied twice), but worth knowing when
  writing tests.
* `wait_for=applied` also returns before the next push sees the effect
  (already in `doc/rust-node-review-notes.md`); the check waits two blocks
  after it sets an account's key. (Since gofractally/psibase#2419 the level
  is `block` and the Rust node holds its reply until the block is the head;
  the C++ node, which the check runs against, does not yet, so the wait
  stays.)

## Not verified

* **x86-64 and Linux.** Everything ran on arm64 macOS.
* **A PKCS #11 device other than SoftHSM 2.7.0**, in particular one without
  `CKM_ECDSA_SHA256` (the prehash path was not exercised: SoftHSM has the
  mechanism), one with a PIN pad (`login_protected`), and one that cannot
  generate keys (the import fallback of `generate`).
* **`find_token` with more than one module or token**, and the `matches_*`
  rules for library and slot attributes, beyond unit tests written from the
  C++.
* **The plan's acceptance through the Rust node** (`test_block_signing.py`,
  the SoftHSM cases of `test_crash.py`, signatures "accepted by the verify
  services run under T10"): there is no Rust node yet. What was done instead
  is the same check through the C++ node.
* **Concurrent use of one token by two processes.** The check stops the
  node before this crate opens the token.
* The OpenSSL the node links is 3.x (`/opt/homebrew/opt/openssl@3`); the
  `openssl` command the check compares key files with is 4.1.0. Both write
  the same bytes for these keys as far as the node-side comparisons show.

## Risks

* **Unloading a PKCS #11 module can crash the process.** Dropping the last
  `Pkcs11Library` finalizes the module and closes the shared library
  (`cryptoki` does both). With SoftHSM 2.7.0 on macOS, doing that on a
  thread that then exits is a segmentation fault at an address inside the
  unloaded library (seen in `tests/softhsm.rs`, which therefore leaves the
  module loaded; `prover-tool`, which unloads on the main thread at exit,
  does not crash). The C++ node unloads modules on its chain thread, which
  lives as long as the process. The node task that wires this in should
  unload only on a thread that outlives the module, or not unload.

* A key file with a mismatched or hybrid public point starts a C++ node and
  stops a Rust node (difference 1). Deliberate; needs the owner's nod.
* `k256` / `p256` are pinned with `=`. A change of version is a change of
  the block signer and should be re-checked with `capture/prover_check.py`.
* The passphrase and PINs are held in ordinary `String`s; private keys are
  zeroized by the `ecdsa` crate, PEM/DER buffers that held them are not.

## In the node (branch `rust-node-produce`, plan T23)

Nothing in this crate changed. `psinode-rs` now signs with the
`CompoundProver` of its `--key` options: blocks, state checkpoints and the
consensus messages of CFT and BFT (`../psinode/src/producer.rs`,
`NodeProver`; the fork database wraps it in its own `CheckedProver`, the
C++ "No key found for ..."). `POST /native/admin/keys` makes a
`SoftwareProver` (generated, or from `rawData`), adds it, and rewrites the
config file's `key` lines with `psinode_options::config::rewrite_keys`.
Every signature of the live production runs was verified by C++ nodes
through the chain's verify services (thousands of block signatures, state
signatures, votes, prepares, commits and view changes; none refused).
PKCS #11 provers and the secrets file are still not used by the node.
`../psinode/NOTES.md`, "Production".
