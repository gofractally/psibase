# VerifyWasm

This network package provides a single proof service, `verify-wsm`. A client can prove that a particular Wasm program, given specified bytes and a fuel budget, returned a particular result. The verifier runs the program on the node. This is a replayable computation claim. It provides neither authentication nor proof of time spent mining.

## Network rollout

Upgrade the nodes that produce and verify blocks together. They must implement the same `env.verifyWasm` admission, fuel, execution and output rules. Install `VerifyWasm.psi` under network authority once and allow the verification context to commit. The account must delegate to `root` via `auth-delg`. Upgrade Supervisor and clpsi so client plugins can attach the shared verifier's evidence. Older clients can refuse the attachment.

The network service has `isVerify`. The applications using it need ordinary accounts only. A new computation travels as proof bytes. Its code never goes through SetCode or enters the consensus service list. This feature leaves SetCode flag permissions unchanged.

## Contract for an application

1. Specify an exact program or derive it deterministically. Store its expected SHA-256 digest in application state. Encode the authorized input or define how the program validates its input and echoes the essential fields in its output.
2. Use [the Rust SDK](../../../rust/psibase/src/verify_wasm.rs) to build one `Request::proof()` and one `claim(...)` from the program hash, input hash, fuel and expected output. Add the proof and claim to the normally authorized transaction as evidence for `verify-wsm`.
3. In the consuming action, require the appropriate verified claim in the transaction. Reconstruct the statement from trusted policy, signed sender, action arguments and state. Check validity, expiry and reuse before applying the result. A caller can supply an arbitrary program and input to this generic verifier. Trusting their choice of code hash would let them choose the rules. A claim does not bind the transaction hash, so any application-specific replay protection must be explicit.

[LuckyBlock](../../user/WasmPow/README.md#compact-batch-format) pins the round's generated code and checks that its output contains the active seed, difficulty, signed owner and next sequence. It leaves the list of winning nonces private to the proof-verification phase. The proof bytes themselves are public.

## Wire format

All integer fields are unsigned little-endian. The domain string ends with one zero byte. Hashes are the raw 32 bytes.

```text
proof = fuel:u64 || code_length:u32 || code || input
claim = SHA256("psibase/verify-wasm/v1\0" || SHA256(code) || SHA256(input) || fuel:u64)
        || SHA256(output)
```

The service rejects an incorrect request commitment before calling the host. The intrinsic returns the output length and publishes the output via the caller's `getResult`. The service checks the second half of the 64-byte claim against those bytes.

## Guest interface and limits

The host permits one invocation in a proof verification context from a verifier service. The child spends a service slot and call depth and inherits the remaining stack limit and deadline. The node admits its code under the normal chain policy, proof VM configuration and verifier VM version with tighter resource limits. It then instantiates fresh memory, invokes `start(0)` and calls `called(0, 0)`.

| Resource | Limit |
| --- | ---: |
| Wasm code | 1–65,536 bytes |
| Input | 65,536 bytes |
| Output | 4,096 bytes |
| Linear memory | 16 Wasm pages or the lower chain limit |
| Fuel | 1–400,000,000 |

Only the following imports in module `env` are allowed. All parameters and return values below are Wasm i32.

| Function | Behavior |
| --- | --- |
| `getCurrentAction() -> length` | Exposes the opaque input bytes to `getResult`. There is no action envelope. |
| `getResult(ptr, size, offset) -> length` | Copies at most the requested number of available bytes. Returns the entire available length. |
| `setRetval(ptr, size)` | Sets the output once and clears the exposed input. The default output is empty. |
| `sha256(ptr, size, dest)` | Hashes a byte range and writes 32 bytes. Overlap is allowed. |

Each host call costs 500 fuel plus one per copied byte or ten per byte hashed. Metered execution also charges the guest instructions. A trap, invalid resource request or exhausted budget fails verification. The guest cannot enter another service, invoke another proof, access the database, read a clock or use the network.

## Cache and operational cost

Both node implementations share compiled code across requests within a process. The key includes the code hash, VM limits and version. Concurrent misses for one key share compilation. At most two distinct compilations run concurrently. The least recently used entries are evicted above 256 modules or 64 MiB of compiled module images. Active calls keep their references until they return. The cache has no disk artifacts and is empty after restart.

Admission and cold compilation happen outside guest fuel. The watchdog can interrupt execution, including after waiting for a compilation. A shared compilation can finish even after one caller times out. A stream of new programs can therefore consume compilation resources. Measure cold and warm behavior under expected load and size the network's existing admission and verification queues accordingly. Successful proofs still carry the module bytes for replay on a cold node.
