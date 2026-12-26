# Deployment verification on Mac

## Signed deployment directory (format 2)

The network operator enrolls a stable single-producer CFT chain with a dedicated P-256 verify-r1 signing key and a [deployment root in its headers](../../../../../doc/consensus/deployment-directory.md). The trust anchor comes from an independently trusted synchronized Unix socket. The serving endpoint and app content may be untrusted. Do not enroll from the public file server. The producer key must be exclusive to this chain because block signatures do not contain a separate chain ID.

On the operator machine, run from `rust/node/psibrowser` with an absolute socket path, a canonical host and optional port, and a new output file. The node must have `PSIBASE_DEPLOYMENT_PROOFS=1` enabled. Additional arguments identify entry points for legacy Supervisor import aliases. The tool follows their imports and the four core accounts. No app inventory or historical event receipts are needed.

```sh
node pside/verified/enroll.mjs "$SOCKET" "$AUTHORITY" "$DESTINATION" appstore accounts
```

Install the file before signing the application at `Contents/Resources/verified/<authority>.json`, replacing a port separator with an underscore. For testing, use an absolute `PSIDE_TRUSTED_CHECKPOINT` path. Treat the file and any legacy import maps as trusted policy. Refresh the enrollment after a change to those maps, the producer or consensus. A plain app update needs no new enrollment. A format 2 error never causes a retry using format 1 or an unverified URL.

At startup the Mac requests a PSSZ summary from `/native/deployments` and proofs for Home, Supervisor, Vault and Common API. For another app, it requests the account proof when its files are first needed. It verifies the account number, signed block ID, signature, consensus commitment, self-commit, timestamp and path to the deployment root. It persists the highest accepted block under the trusted profile, rejects lower heights and conflicts, and checks parent linkage for consecutive blocks. It accepts a gap only under the pinned exclusive producer trust model. This verifier cannot validate a rotation, multiple producers or finality certificates. Other consensus configurations fail closed.

A trusted clock is required. Headers older than 90 seconds or over 5 seconds ahead are refused. The server can withhold a newer block within that interval if the Mac has never seen it. This check cannot establish the latest possible head under a network partition. The client needs connectivity. A public receipt alone cannot guarantee freshness.

A new root invalidates the cached proofs. Changed active app code or files require reopening the network to keep a single release in the running window. An unrelated release does not require restarting Home. The Mac checks the published service, query, numbered index and validator accounts when the package includes their Wasm. It checks downloaded server Wasm against the corresponding code hash. Node-local Wasm has no on-chain code target.

Directory listings use the deployed Files JSON endpoint by CID, once per site per session. The verifier reconstructs the UnixFS links including names, sizes, codecs and stored encodings and verifies the folded root. It then checks file bytes against those CIDs before giving them to WebKit. App queries keep their binary PQL bodies and liveQuery block stamps. RPC data, dynamic listing images, transaction outcomes, remote content interpreted by apps, and the correctness of legitimately deployed software remain outside the deployment proof. A private window proxy and local page policy apply in both formats.

To run the live release tests, use a dedicated signed fixture with Home, Supervisor, Vault and App Store. A private test CA may be specified with `PSIDE_TEST_CA` for localhost in test builds only. The production build uses standard TLS validation.

```sh
export PSIDE_TRUSTED_CHECKPOINT="$DESTINATION" PSIDE_TEST_AUTHORITY="$AUTHORITY"
cargo test --locked --features pside --bin pside -- --ignored --nocapture signed_chain
```

## Legacy deployment checkpoint and observer (format 1)

1. Install a trusted deployment checkpoint with the app. PsiDE never learns a root of trust from the website. A checkpoint includes the chain, network authority, irreversible height, event receipts, file links, site settings and legacy plugin import maps. The desktop app uses the network's Merkle library to verify inclusion and header IDs, then checks the chain, emitter, account and event value. It reconstructs each UnixFS site folder and compares its digest with SiteSet. Published server Wasm entries must have corresponding CodeSet receipts.
2. Before opening Home, check Home, Supervisor, Vault and Common API with a trusted observer. Recheck those sites and the requested app before returning each resource. Check before forwarding a POST. Active code checks cover the named service, its subaccounts and the package's additional Wasm services. A Unix observer reads current IPFS and SetCode rows. An independent HTTPS observer reports the latest Merkle receipt for each key. Both must report the pinned chain and an irreversible height at least as high as the checkpoint. The client saves a minimum checkpoint height and checks for backward movement during the session.
3. WebKit uses a private HTTPS origin and a dedicated data store. A per-window proxy validates tunnel authority, TLS identity and HTTP host. Upstream connections use normal certificate checks. Only the dedicated observer client can send the privileged local header, and only over the operator socket. Requests from WebKit cannot supply its queries.
4. Resolve directories, SPA fallbacks, common assets, MIME types, content encoding, redirects and CSP using trusted metadata. Recompute file IDs from raw bytes including stored Brotli representations, chunking and UnixFS links. Check published service Wasm against CodeSet on download. Discard server-provided file headers and validators. Responses use no-store. Block service workers and server-directed plugin cache selection. A changed deployment set gets a new website store. The embedded login and signup pages use local templates. Data routes have restricted MIME types, nosniff and a sandbox. The legacy plugin resolver uses the operator's import map.
5. A change to a different app blocks that app when requested. A changed core deployment blocks opening Home. Failed checks never retry using an unverified origin.

This protects the delivery of deployed app files against a malicious HTTP origin, assuming a trusted Mac, installer and independent observer. The operator's checkpoint authenticates the included headers. PsiDE does not independently verify consensus transitions or finality certificates. A web server controlling the observer could conceal an upgrade. The Unix socket and web listener on a single node share the node's trust boundary. A separate, synchronized observer is required for protection against compromise of that node. A server can still deny service. A new release cannot retract code already running in an open document.

Live application data, RPC semantics, transaction execution, builds from source, media outside verified packages and files downloaded and interpreted by application code have separate trust requirements. Boot services without CodeSet events have no independent service code proof. Generated pages and legacy linkage are trusted local inputs. The proxy supports HTTP requests for the selected network. External web destinations, WebSockets, offline site loading, arbitrary service-generated HTML and automatic migration of local storage between releases are outside this preview.

### Provision an observer-backed network

Run from `rust/node/psibrowser` on a trusted synchronized operator machine. Use Node with built-in TypeScript support, such as 22.22 or 24. Provide an absolute socket path, the canonical HTTPS authority without a scheme, a new destination file and an independently provisioned observer. Ensure the snapshot is taken after releases have become irreversible.

```sh
node pside/verified/checkpoint.mjs "$SOCKET" "$AUTHORITY" auto "$DESTINATION" "unix:$SOCKET"
```

The last argument can instead be `https://observer.network.example` for an independent HTTPS server with the same chain and retained receipts. Configure the observer path for the receiving machine. The Unix path supports a leading `~/`. The HTTPS transport requires normal trust and refuses the identical website endpoint. Different domain names alone do not establish independence.

`auto` scans retained event blocks, resolves hashed account names through Accounts, walks each deployment once and checks the latest receipts again at the end. For a network with incomplete history, replace `auto` with a trusted inventory file containing `{"sites":["home", "..."],"codes":["app","app+1"]}`. Every listed current deployment still needs a retained receipt. Protect the last live receipt and its inclusion path when pruning. The exporter refuses overwrites. Validate the result using the native test below before signing a distribution.

Install as `Contents/Resources/verified/<authority>.json` with a port separator replaced by an underscore, for example `tix31.localhost_9657.json`. Sign the complete app after installation. For operator tests, `PSIDE_TRUSTED_CHECKPOINT` accepts an absolute path to a locally trusted checkpoint. Never point it at a file obtained from the site being checked. Refresh the checkpoint after a deployment and restart the client. The app never starts a node for this mode.

## Test without a personal Keychain

Use a dedicated test binary and a temporary directory. The test feature requires a network argument, uses an ephemeral data store and an in-memory WebCrypto key, and omits the native passkey and AI adapters. It is unsuitable for personal accounts. In the normal client, WebKit uses the login Keychain. Ad hoc rebuilding can trigger new access prompts even with different application data directories. Distribute persistent builds with a stable signing identity.

```sh
cargo test --locked --features pside --bin pside
export PSIDE_TRUSTED_CHECKPOINT="$DESTINATION" PSIDE_TEST_AUTHORITY="$AUTHORITY"
cargo test --locked --features pside --bin pside -- --ignored --nocapture live_checkpoint
PSIDE_DATA_DIR="$(mktemp -d)" cargo run --locked --features pside-webkit-test --bin pside -- --network "$AUTHORITY"
```

Run individual ignored tests by name. The separate pre-existing passkey persistence test uses the actual login Keychain. For `all_assets`, put the captured stored bytes in `$PSIDE_REPLAY_FIXTURES/assets/<CID>`. The `hostile_site_replay` test also requires a superseded Home site entry in `old-site.json` and matching bytes under `old-assets/<CID>`. Use a disposable test network. These tests send no updates.

## Measure the format 1 observer

```sh
mkdir -p "$RESULTS"
node pside/verified/measure.mjs "$SOCKET" "${AUTHORITY%:*}" "$RESULTS"
```

The read-only diagnostic scans up to 120,000 headers and 2,000 event blocks, compares event roots, estimates logical index rows and samples a fixed set of development apps. It reports median and maximum elapsed socket time after one warm-up, using ten observations per query. It writes `metrics.json` and `inventory.json` to an empty results directory. Logical bytes exclude database framing, page allocation, historical state deltas and replication. The export runs once per release. The Unix client rechecks current rows on each request and does not require the node to regenerate proof paths for individual files.
