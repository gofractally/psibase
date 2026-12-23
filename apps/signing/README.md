# Signing

`signhash`: keys held by named providers for the apps that own them
(the bridges), and signatures of exact 32-byte digests. A service other
apps depend on; it has no page.

Owner: unassigned. State: live. Not installed by default.

```
apps/signing/
  psibase.json  profile.json  terms-of-service.md  appstore/
  service/            signhash: keys, requests, signatures      -> server/service.wasm
    src/tests.rs        tests on a simulated chain
  query/              signhash+1: what a provider's daemon reads -> server/query.wasm
  core/               key derivation and signing, shared by the service and the daemon
  offchain/daemon/    the provider's program (see "Daemon"); NOT deployed
  tests/walk.sh       the first-time walk on a real chain, from the command line
  build.sh            ./build.sh makes signing.app/; ./build.sh test; ./build.sh daemon
```

```sh
./build.sh                       # the two services, then signing.app/
./build.sh test                  # core's test, the daemon's 5, and 5 tests on a simulated chain
../../tools/check-app signing    # the four checks, on a fresh chain
```

The psibase crates come from this repository, not from crates.io:
`./build.sh` writes `.cargo/config.toml` (`tools/configure.mjs`), which
points each at the checkout. Run it once before any `cargo` command of your
own. Without that file cargo takes `psibase 0.29.0` from crates.io, which is
older than the tree (it knows nothing of long account names) and must not
be used.

## What does not fit the shape yet

- **The query service answers REST** (`GET /snapshot?provider=`), which is
  what the daemon polls, not GraphQL with connections.
- **A deploy registers no schema**, so `psibase push` with JSON arguments
  (which is how the daemon publishes) works only after the account has
  sent `packages.setSchema` itself; `tests/walk.sh` does that as a step.
- **The daemon reads with no session.** On a network that asks who is
  asking, `/snapshot` is answered only if `signhash` has made its host
  public (`http.setPublic`), which shows every provider's pending requests
  (digests and public keys) to anyone. `tests/walk.sh` does that on its
  throw-away development chain ONLY; it is not what the app does when it is
  deployed, and whether the host is ever public is the owner's decision.
  See "A daemon that signs in" below for the alternative.
- **The daemon is an outside program** run by each provider; nothing in
  the folder installs or starts it.
- **The icon is a placeholder mark** (the store has drawn none for it).

# The service

`signhash` is a Psibase service for owner-authorized cryptographic operations.
It has no dependency on the Bitcoin bridge. Its separate Rust daemon depends on
`signing-core`, HTTP, local file locking, and the Psibase CLI. It does not import
the Bitcoin library and does not contact Bitcoin nodes or explorers.

## Contract interface

1. An application calls `newKey(provider)`. The service records the calling
   account as the immutable owner and allocates a key ID.
2. After the request is irreversible, the selected provider publishes an
   extended public key with `publishKey`. Publication requires that provider's
   Psibase authority. A published key cannot be replaced.
3. Only the owner can call `requestHash(key, path, hash)`. The digest is exactly
   32 bytes. `path` optionally identifies public, non-hardened descendants.
4. The provider waits for the request to become irreversible, derives the
   requested private key, signs exactly that digest, and calls `publishSig`.
5. The service verifies the ECDSA signature against the derived public key and
   requested digest before storing it. Any participant can relay a valid result.

Version 1 supports **secp256k1 ECDSA prehash signing**, canonical low-S signatures
encoded as 64-byte `r || s`. The application supplies protocol-specific hash
construction and signature encoding. For example, BTC Bridge computes BIP143
sighashes and converts responses to DER with a SIGHASH_ALL suffix. Attestation
applications must put their own chain, domain, nonce and message commitments
inside the digest where their protocol requires them. The generic service must
not change the digest because that would invalidate external protocol signatures.

Each key ID selects a hardened branch of the provider's independent master
seed. Public derivation below an application key cannot cross into another
application's hardened branch. No private key is published on chain.

## Public interface: actions

| Action | Who | What |
|---|---|---|
| `init(deployment, providers)` | the service's own account, once | names the providers |
| `newKey(provider) -> u32` | an app | asks a provider for a key the app owns |
| `publishKey(key, public_root)` | that provider, once the request is final | the key's public half; it cannot be replaced |
| `requestHash(key, path, hash) -> u64` | the key's owner | asks for a signature of a 32-byte digest, and says the request as a provable event (below) |
| `sayAgain(request)` | anyone | says a waiting request's event again, in this block and in the same bytes (below). Refused for a request that is answered, or for none. Nothing is stored |
| `publishSig(request, signature)` | anyone relaying it | stored only if it verifies |
| `getKey(key) -> Key`, `getRequest(request) -> HashRequest` | anyone | the row; fails if there is none |
| `findRequest(request) -> Option<HashRequest>` | anyone | the row, or none. For another app's query service, which cannot open this service's tables |

## Public interface: a request's provable event

`requestHash` says each request a second time, as a merkle event
(`merkle.emit`): a leaf under the event root of its block's header. A row
can only be read from a node, which may say anything; a leaf can be PROVEN
from the block headers the producers signed
(gofractally/psibase#2732). The `merkle` service must be on the chain; a
chain that has `tokens` has it (the Tokens package depends on it).

| | |
|---|---|
| emitter | `signhash` (the merkle service takes it from its caller, not from an argument) |
| key | 9 bytes: `01`, then the request's id, the highest byte first (`signing_core::request_key`) |
| value | the record `signing_core::Requested`, packed (PSSZ): `id` (u64), `key` (u32), `provider` (the account's number, u64), `path` (at most 8 u32), `digest` (its 32 bytes) and `public_key` (its 33 bytes, SEC1 compressed). Bytes, never hex text: 87 bytes and four for each child of the path, 119 at most |
| kept | 30 days, the most the merkle service keeps a proof |

The record holds everything a signature depends on, so a daemon needs no
row beside it. `Requested::read` answers a record only for bytes that are
exactly one. A key request (`newKey`) gets no event: what answers it is a
public key, the same whoever asks.

**Said again.** A proof is kept 30 days, and a daemon proves a request
from the producers it has followed to, never from an earlier set. A
request whose first event can no longer be proven to its provider (the
days passed; the producers changed and no node kept the commits across
the change) is said again with `sayAgain(request)`: the same call to
`merkle.emit`, byte for byte, in a block of today. Anyone may call it and
pays for the transaction as for any other; the request's row is not
changed.

**Built and not built.** The service says the event, and tests pin its
key and its bytes (`core`'s `a_requests_event_is_these_bytes_and_is_read_only_exactly`,
`service/src/tests.rs`'s `a_request_is_said_as_a_provable_event`) and
that a request said again is said in the same bytes
(`a_waiting_request_is_said_again_by_anyone_in_the_same_bytes`). The
daemon has the check of a request's proof (the next section) and DOES NOT
USE IT YET: a pass still believes its node about what was asked.

## The proof a daemon checks (built, not yet used)

`offchain/daemon/src/proof.rs` is what a daemon will sign on
(gofractally/psibase#2732). The node it asks hands it, and it believes
none of it:

- the event's value, and the event's path to its block's event root;
- that block's header, the headers after it up to a block the producers
  committed, and their commits of that block;
- each change of producers since the last one the daemon followed.

`merkle+1`'s `blockProofs` answers all three for an emitter's keys, and
its `descent` answers the line of producers from the chain's first block.

| Function | What it gives |
|---|---|
| `first(chain id, descent)` | the producers of the chain whose first block has that id (the id the provider names in the daemon's configuration), by changes each made final by the set before it |
| `follow(where it stands, descent)` | the same for a daemon that already stands somewhere: forward along that line, never back and never aside |
| `request(where it stands, what was handed)` | the request's record, its block's id, and where the daemon stands after the proof |

When there is no record, it says why by what the daemon does next:

| | |
|---|---|
| `Wrong` | what was handed is not a proof: a signature that is not a producer's, a leaf that is not under the header's event root, headers that are not a chain, producers that are not reached from the daemon's own, a value that is not exactly a request's record. The node is believed about nothing else |
| `Never` | nothing is wrong, and the request can never be shown: a crash-tolerant chain; finality by one aggregated signature; a producer's key of a kind the daemon does not verify, said with the producer's name and the key's verify service; producers who changed to another verify service, or another version of one; producers with no key, who sign nothing (a chain started with no block key has such a first producer, and its line cannot be followed from its first block) |
| `Behind` | the proof follows more changes of producers than one proof may ask signatures for (the relay's limit, 256): the daemon follows the producers first |
| `NotYet` | the node is behind the daemon |

The checks of the headers, the commits and the path are the relay's
(`packages/user/Relay/core`: what one chain applies to another chain's
proof), used as they are. The daemon makes each claim itself, from where
it stands and from the proof, and verifies every signature with its own
code: `verify-k1` and `verify-r1` keys, by those services' own rules
(64 bytes, s in the low half, a point written as the service takes it).

Tested on a chain made by hand with real keys (`./build.sh test` runs
them; `offchain/daemon/src/proof/tests.rs`): a request shown from each
place a daemon can stand, a node that invents a request with forged
commits or with producers of its own, and every other way a proof was
found to be wrong.

**What it costs.** The relay's checks are written on the `psibase` crate,
so the daemon is now built with that crate and everything it needs: its
lock file names 428 packages where it named 124.

**What is still trusted.** More than two thirds of the producers the
daemon stands with, for as long as it stands with them: a daemon that has
not been shown a change of producers yet still takes the old set's
commits. The chain id the provider named. The code at `signhash`. The
daemon's own machine.

And that the producers keep their keys to one chain. A proof of a block
does not name its chain: a commit signs the block's id, the producer and
its key, and where a daemon stands is a hash of the producers' names, keys
and verify services. If the same accounts produced two chains with the
same keys and the same verify services, a block final on one would pass as
a block of the other. Development chains started from one default key are
in that position; a network whose producers hold a key for it alone is not.

## Security boundary

The application contract is the spending/attestation authority. The daemon does
not second-guess its transaction policy. A bug or malicious upgrade in that
contract can authorize an unwanted digest; a valid finalized request will be
signed. Requests whose signatures may have escaped cannot safely be revoked.

Each production provider must validate Psibase consensus/finality using its own
trusted node, pin the signing deployment identity, and protect its own secret.
A remote endpoint's JSON claim about finality is not a cryptographic finality
proof. The daemon rejects stale chain timestamps, mismatched deployment/key
identities, and mutation of previously observed finalized requests. Its journal
is flushed before signature publication, and an OS lock prevents concurrent use
of the same journal. What keeps a provider from signing another provider's
rows is the KEY, not the name a row carries: every key is derived from the
provider's own secret, and a key row or a request whose public key is not
the derived one is refused with nothing signed, journalled or published
(`offchain/daemon`'s tests, run by `./build.sh test`; each fails if its
check is taken out). The name on a row is only how the daemon tells an
answer to its own question: the query service finds rows by the provider's
number and writes each one's provider in the spelling the question used, so
a provider whose name has no short form (its number is written `#...`) is
served like any other, and a row spelled otherwise stops the pass. What the
daemon cannot tell is a request its node
invented under the provider's own key: it believes its node about what was
asked. (The service now says each request provably, and the check of
that proof is built, see the sections above; a pass that signs only on it
is the next step of gofractally/psibase#2732 and is not built.) Provider queues use separate pending indexes and bounded
read pages. Provider resource pricing/admission and hardware key backends remain
production integration work; do not expose an unfunded daemon to arbitrary
request volume.

The included file-based backend is for the isolated regtest demonstration.
Keys and journals are mode 0600 under a mode 0700 directory. All three demo
providers run on one machine; genuine 2-of-3 independence requires separate
operators and machines.

## Daemon

`offchain/daemon` is the provider's program. **Who runs it: each provider,
on a machine of its own, beside a psibase node it trusts.** It is not
deployed with the app and the chain never runs it.

```sh
./build.sh daemon
offchain/daemon/target/release/signing-daemon generate PRIVATE_DIR
offchain/daemon/target/release/signing-daemon watch CONFIG.json
```

`generate` creates three disposable secrets and a public deployment ID (for
a demonstration: three providers on one machine are not three custodians).
The configuration names the trusted node's URL and Host, the psibase
command (and, with `cli_proxy`, the node's own socket for it), the provider's account, the path of its custody secret, the path
of its psibase account key (`auth_key_path`), the deployment identity and
the journal's path. Publication is signed with the provider's own account
key. The configuration holds no Bitcoin or Ethereum setting: the daemon
signs digests and knows nothing of what they are for.

## A daemon that signs in (not built)

What it would take for the daemon to read as the provider, so that the
host need not be public:

1. **The daemon signs in.** It already holds the provider's psibase account
   key (`auth_key_path`). At start, and again when the token expires, it
   asks the node for a session for that account at `signhash`'s host, the
   way `clpsi login` does (a signed sign-in transaction answered with a
   token), and sends the token with each `/snapshot` request.
2. **The query service answers a provider only about itself.** `serveSys`
   is given the signed-in `user`; `/snapshot?provider=X` is answered only
   when `user` is `X`, and refused for anyone else, a visitor included.
3. **Nothing public.** `http.setPublic` is not sent; the walk drops that
   step and signs the daemon in.
4. **The psibase command the daemon publishes with** goes on using the
   provider's key; it needs the service's schema, which a deploy does not
   register yet (today: `packages.setSchema`, or the node's own socket
   through `cli_proxy`).

Size: the sign-in and token refresh in `offchain/daemon` (the part that
needs care: a native program holding a session), a three-line check in
`query/src/lib.rs`, one test of the refusal, and the walk.
