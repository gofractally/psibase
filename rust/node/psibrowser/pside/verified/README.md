# Deployment verification on Mac

## What the client checks

1. Install a trusted deployment checkpoint with the app. PsiDE never learns a root of trust from the website. A checkpoint includes the chain, network authority, irreversible height, event receipts, file links, site settings and legacy plugin import maps. The desktop app uses the network's Merkle library to verify inclusion and header IDs, then checks the chain, emitter, account and event value. It reconstructs each UnixFS site folder and compares its digest with SiteSet. Published server Wasm entries must have corresponding CodeSet receipts.
2. Before opening Home, check Home, Supervisor, Vault and Common API with a trusted observer. Recheck those sites and the requested app before returning each resource. Check before forwarding a POST. Active code checks cover the named service, its subaccounts and the package's additional Wasm services. A Unix observer reads current IPFS and SetCode rows. An independent HTTPS observer reports the latest Merkle receipt for each key. Both must report the pinned chain and an irreversible height at least as high as the checkpoint. The client saves a minimum checkpoint height and checks for backward movement during the session.
3. WebKit uses a private HTTPS origin and a dedicated data store. A per-window proxy validates tunnel authority, TLS identity and HTTP host. Upstream connections use normal certificate checks. Only the dedicated observer client can send the privileged local header, and only over the operator socket. Requests from WebKit cannot supply its queries.
4. Resolve directories, SPA fallbacks, common assets, MIME types, content encoding, redirects and CSP using trusted metadata. Recompute file IDs from raw bytes including stored Brotli representations, chunking and UnixFS links. Check published service Wasm against CodeSet on download. Discard server-provided file headers and validators. Responses use no-store. Block service workers and server-directed plugin cache selection. A changed deployment set gets a new website store. The embedded login and signup pages use local templates. Data routes have restricted MIME types, nosniff and a sandbox. The legacy plugin resolver uses the operator's import map.
5. A change to a different app blocks that app when requested. A changed core deployment blocks opening Home. Failed checks never retry using an unverified origin.

This protects the delivery of deployed app files against a malicious HTTP origin, assuming a trusted Mac, installer and independent observer. The operator's checkpoint authenticates the included headers. PsiDE does not independently verify consensus transitions or finality certificates. A web server controlling the observer could conceal an upgrade. The Unix socket and web listener on a single node share the node's trust boundary. A separate, synchronized observer is required for protection against compromise of that node. A server can still deny service. A new release cannot retract code already running in an open document.

Live application data, RPC semantics, transaction execution, builds from source, media outside verified packages and files downloaded and interpreted by application code have separate trust requirements. Boot services without CodeSet events have no independent service code proof. Generated pages and legacy linkage are trusted local inputs. The proxy supports HTTP requests for the selected network. External web destinations, WebSockets, offline site loading, arbitrary service-generated HTML and automatic migration of local storage between releases are outside this preview.

## Provision a network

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

## Measure the observer

```sh
mkdir -p "$RESULTS"
node pside/verified/measure.mjs "$SOCKET" "${AUTHORITY%:*}" "$RESULTS"
```

The read-only diagnostic scans up to 120,000 headers and 2,000 event blocks, compares event roots, estimates logical index rows and samples a fixed set of development apps. It reports median and maximum elapsed socket time after one warm-up, using ten observations per query. It writes `metrics.json` and `inventory.json` to an empty results directory. Logical bytes exclude database framing, page allocation, historical state deltas and replication. The export runs once per release. The Unix client rechecks current rows on each request and does not require the node to regenerate proof paths for individual files.
