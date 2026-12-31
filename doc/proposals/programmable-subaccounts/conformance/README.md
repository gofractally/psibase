# Cross-language checks

From the packet root run

```sh
python3 conformance/check.py
node --test pit/*.test.mjs supervisor/*.test.mjs
python3 conformance/check_wire.py /path/to/psio
```

The first command needs Python 3, a C++17 compiler with unsigned 128-bit arithmetic and rustc with the 2021 edition. The second uses Node 22+ WebCrypto. The third needs a C++23 compiler, PSIO headers and prerequisites, Cargo's offline dependency cache and the exact PSIO Git checkout at `c9504032f069cdb49c6d6b7f6cf6a7add4a0413d`. Set CXX or CXXFLAGS to select your compiler and Boost includes. Builds use temporary directories.

## What the files establish

- [vectors.json](vectors.json) contains 76 frozen input and output pairs. [model.cpp](model.cpp) and [model.rs](model.rs) independently implement the small pure transformations. They do not open a chain, authorize an actual user, call a deployed service, charge fuel or test rollback. Each case is independent. A simulated rollback input means that only the old state should be observed.
- [wire.txt](wire.txt) is a separate set of ten exact byte checks, regenerated in memory by [wire.cpp](wire.cpp) and [wire.rs](wire.rs) from matching field definitions with the pinned **real PSIO libraries**. Columns are name, hexadecimal method number (dashes for data), and lowercase key bytes or PSSZ bytes. The examples use Bob+2, label pit, authService self, authSequence 2 and txSequence 0. The by-hash example uses 32 bytes of 11 hex, type 0, version 1. These are serialization fixtures. No claim that the dummy hash is installed or the Pit policy allows promotion.
- Account is 46 bytes on this wire, with a 0x2d header followed by its 45-byte fixed part. Account, AccountAs and AccountBoth differ only in the final state byte (00, 02, 03). The index is a 35-byte ordered key. The two representations use different integer byte order. Compare the generated service bindings after implementing them. Verify the exact action argument types, reflected names and results too. Changing PSIO bounds can change wire bytes.
- [quote-vector.json](../pit/quote-vector.json) contains a fixed 220-byte signed statement, exact SHA-256 digest, public key, low-S P-256 signature, 169-byte dynamic rawData and 133-byte detached proof. Numbers in the decoded example are decimal strings. Chain, id and key are hex. No private key is included. Both adapters should accept the checker proof and reject a one-byte modification. An ordinary transaction signature is a separate operation.

- [add_as.test.mjs](../supervisor/add_as.test.mjs) tests the generic builder, reference ownership, consent, verifier ordering, immutable signing and structured refusals without app imports. [Pit integration](../pit/add_as.test.mjs) exercises the same builder with real signed offers. The models use structured objects and a test-only encoding. Actual PSSZ, plugin isolation, resource metering, durable approvals, the vault and chain inclusion require the [integration suite](../SUPERVISOR.md).

## Attaching implementations

Use `python3 conformance/check.py /path/to/cpp-adapter /path/to/rust-adapter` with two executable wrappers. Consume one text input per line on stdin, reply with exactly one line on stdout. Diagnostics go to stderr. Use a fresh fixture per line. Do not read expected replies in either adapter. Hexadecimal IDs are 16 digits, packed fields are 32 digits. Boolean inputs are 0 or 1. The state input is a decimal bitmask. Other numbers are unsigned decimal.

| Input | Reply |
|---|---|
| `label child mode text` | Packed fullName, state byte as two hex digits, complete table 4 key, raw value in hex. A tilde is the empty-label sentinel in the fixture protocol only. With no index, output two tildes. |
| `state authService flags event` | Child state in decimal followed by decider as a 16-digit hex ID. Events are read, rename, freeze, restore, assign and install. The latter two model replacement with the supplied service in effect. Bits above bit 1 fail. |
| `move sequence mode event` | Committed child sequence, resulting mode and number of AuthSeqMoved events for that child. The upstream case changes only the publisher. Events assume all other checks succeed except the named failure. |
| `dispatch child context mode live authorized` | Target sender in hex, `no-dispatch` for login/precheck, `deny` for policy refusal or the specified error. Live means delegation is available. Other paths assume their own standard authorization. |
| `grant signedSeq liveSeq validFrom expires now terminal acceptsFormat` | `allow` or `deny`. All other checks are valid. A terminal entry means spent or cancelled. |
| Failed validation | `error ` followed by the specified literal |

For chain tests add a trace for each scenario in §10 of [the spec](../IMPLEMENTATION.md). Keep fixture and deployed results in separate files. Each trace should include case ID, starting rows, packed transaction and proof references, auth call order and flags, raw and effective senders, payer, result blobs or first error, ordered events, written and removed key/value bytes, refcount deltas, and final rows. Sort snapshot keys by unsigned byte order. Never sort events. Record build hashes and fuel costs separately. Compare the C++ and Rust trace sets, then replay common signed blocks in the native engine and browser worker using one deployment.

