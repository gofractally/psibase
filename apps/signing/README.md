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
./build.sh test                  # core's test, the daemon's 9, and 6 tests on a simulated chain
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
| `requestHash(key, path, hash) -> u64` | the key's owner | asks for a signature of a 32-byte digest |
| `publishSig(request, signature)` | anyone relaying it | stored only if it verifies |
| `getKey(key) -> Key`, `getRequest(request) -> HashRequest` | anyone | the row; fails if there is none |
| `findRequest(request) -> Option<HashRequest>` | anyone | the row, or none. For another app's query service, which cannot open this service's tables |

### An owner that is told

The service calls nobody: `publishSig` stores a signature and that is all.
It is a provider's DAEMON that can tell a key's owner. Its configuration's
`tell` lists the owners this provider tells (none unless set). For a request
under a key of such an owner the daemon sends ONE transaction of two
actions, both from the provider's account: `signhash.publishSig(request,
signature)`, then `<owner>.sigPublished(request)`. So an owner need not be
asked again and again whether its signatures are there. What a provider and
an owner must know:

- **A telling never holds a signature back, and is not lost with it.**
  Where the chain refuses the two together (the owner's action aborts,
  or the owner has no such action, or the signature was published
  already), the daemon sends the publication alone, in the same look,
  and then the telling alone: a request whose signature is published is
  not shown to the daemon again, so nothing later would tell. Only a
  refusal of the publication alone counts against the request. An
  owner whose action keeps being refused costs its provider two refused
  transactions for each signature, and the daemon says so in its log:
  such an owner is taken off `tell`.
- **A telling refused alone is sent again, a few times.** The daemon
  keeps it and sends it at later looks: after 1 look, then 2, 4 … 64, and
  no more after its eighth refusal (some seven minutes at a look every
  three seconds). It is kept in the daemon's memory only: a daemon started
  again, and a single pass (`once`), tell nobody a second time. An owner
  that was not told is told by whoever sends its `sigPublished` (anybody
  may), or acts when it is next called.
- **The provider pays for what the owner does there.** That is why it tells
  only the owners its operator listed: anybody can be a key's owner
  (`newKey` takes any sender), and an owner nobody listed has nothing of
  its own run at a provider's cost.
- **The owner takes nothing on the sender's word.** `sigPublished` comes
  from a provider's account, not from this service, and anybody can send
  the same action: the owner reads the request here (`findRequest`) and
  acts on what it finds.
- **An owner that is not told loses time and nothing else.** The signature
  is published; what the owner does with it waits for whoever calls the
  owner next. (Anybody who has seen a signature can publish it:
  `publishSig` asks only that it verifies. So `sigPublished` must do its
  work whoever published, and whoever sends it.)

Why the service itself does not call the owner: an action called from
`publishSig` could abort it, and psibase has no call that cannot abort its
caller. An owner whose action aborts would keep every signature under its
keys unpublished and its requests would wait for ever. A daemon is shown
the 256 oldest waiting requests of its provider a look, so 256 requests
that can never be published would hide every other owner's from it for good.

The daemon does not stop at a publication that was not taken: it goes on to
its other requests, offers that one again after 1, 2, 4 … up to 64 of its
looks, forgets it once the request waits no longer, and ends a single pass
(`once`) with the first failure as its error. It cannot tell a refusal by
the chain from a transaction that did not reach it, and treats both so.
(So a pass also ends with an error where somebody else published one of
its signatures first: the chain refuses the second publication. The
request is not shown again, and the next pass does not.)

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
asked. Provider queues use separate pending indexes and bounded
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
signs digests and knows nothing of what they are for. `poll_seconds` (3
unless set) is how often `watch` looks. `tell` (nobody unless set) lists
the key owners this provider tells of each signature it publishes for them
("An owner that is told", above): for the Bitcoin bridge, `"tell": ["btc"]`.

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
