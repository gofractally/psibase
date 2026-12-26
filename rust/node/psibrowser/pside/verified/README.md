# Deployment verification on Mac

## Local release policy

Both hosted profiles apply native update policy. The trust file is scoped to the canonical authority and chain. It is separate from the signed high-water mark. A refusal can advance the verified height without advancing a pin. Only the Mac process writes the book, under an exclusive lock and atomic replacement. A missing book requires explicit initial trust. A malformed or incomplete book blocks startup. The threat model assumes the local client, its application data and the OS are trusted.

Before attaching a protected WebKit store, opening the app transport or installing any privileged bridge, the native client checks the four core identities. One initial confirmation covers the set. On subsequent starts the client asks separately for each change and commits the set together. A rejection or a closed dialog leaves the approved set intact. Reopening, refreshing, changing a version label, or deploying yesterday's release under a new block cannot authorize a different digest.

The displayed fingerprint is SHA-256 of the compact JSON tuple `["pside-release-1", account, siteCID, modules, linkage]`. The modules object has sorted account keys for the app and the service files in the site. Signed networks use the deployment leaf digests including code and VM. Legacy checkpoints use the verified CodeSet payloads when present. Linkage is the app's installed import map. Other applications and their independent deployments are checked under their own pins. The network's normal publication authorization still applies. Publication and personal consent are independent. The producer policy is unchanged.

A verified package may declare `"automatic-updates": false` at the top level of `psibase.json`. This prevents unattended acceptance. True or omission allows the user to opt in for ordinary apps. Unreadable, unsupported or compressed policy cannot grant automation. The request gate checks executable sites before handing their bytes to WebKit. A rejected ordinary release remains blocked for the session. Reopen to review again. The title bar reports an unattended update.

The signed client overlaps four independent proof reads. It applies responses in block order and requires a common signed root, retrying missing claims when a block boundary changes that root. It can fetch four core directories concurrently and independently fetch the policy files of each verified directory in groups of four. Only the latest directory evidence for each core account is cached locally, up to 4 MiB each. Every cache hit reconstructs the content links under a newly proven site CID. No executable response or authorization decision comes from the directory cache.

### Owner approval on a verified Mac network

Initial trust is an explicit native review of the four core apps. Subsequent changes to Home, Supervisor, Vault or Common API require an owner signature, including rollbacks. The same signature is required when approving a pinned ordinary app update. An ordinary app with automatic updates already enabled can still update unattended while eligible. Enabling automation is part of signing an eligible upgrade. The Mac settings menu can turn automation off at any time. The bundled local development node has a separate trust model.

On a trusted, synchronized node with stable account keys, export the public record for your own account. Use the exact authority from network enrollment. Run this command from the repository's `rust/node/psibrowser` directory.

```sh
node pside/verified/owner.mjs /absolute/path/to/node.sock example.org alice owner.json
```

The exporter queries the local Unix socket and checks the chain and a normal auth-sig account twice. It rejects shared owner and active keys. Use a trusted channel for the file and independently check the printed fingerprint. Deployment proofs authenticate published files and code. They do not authenticate account queries from the hosted server. Whoever supplies the first public record supplies the proposed trust anchor.

1. Review the current and proposed fingerprints in the native client. Cancel to leave all pins unchanged.
2. On the first manual update, choose the public JSON and compare the displayed chain, account, sequence and fingerprint. The owner is pinned with the first successful approval. The public record is a snapshot. Owner rotation or revocation on the chain does not update this local pin. A new owner requires independent re-enrollment using a new local profile.
3. Use a matching Suite 3 K1 passkey from the original Mac profile, or select a matching unencrypted PKCS#8 K1 or R1 key file (PEM or DER) in the native picker. The passkey path requires macOS device authentication. No page receives the signing input, passkey result, private key or a signing API. Do not give an owner key or recovery phrase to a web page.
4. Before approving **Vault**, export any local-only work. A new Vault always starts with a new WebKit data store for this network and an independent native passkey namespace. A rollback gets a fresh pair too. The old data stays on disk. This isolates the old sign-in root and local grants, and also hides unrelated browser data such as local projects. There is no automatic login, credential transfer or owner recovery prompt. Use a separate active-only credential for subsequent app sessions.

The signature covers a domain tag, chain ID, authority, account, owner sequence and key, verifier, app, old and new release digests, automation choice, resulting four-app fingerprint, previous receipt digest, counter and random nonce. A native request must still match when the signature comes back. The client checks the signed history and protected releases at startup. Only public data and signatures enter the local pin file. Receipts are local and confer no permission to send transactions. The design assumes trusted native code, OS and local state. It does not protect against restoration of an entire earlier copy of the Mac's application data by a local administrator.

### Reproducing the restart test

Use the isolated, enrolled localhost test chain described below. Set `PSIDE_PIN_TEST_DIR` to a new absolute path inside a disposable test directory. Run `cargo test --locked --release --features pside --bin pside -- --ignored vault_restart_fixture` in separate processes with `PSIDE_PIN_PHASE=baseline`, then publish a different Vault site on the isolated network and run twice with `PSIDE_PIN_PHASE=reject`. Restore the original deployment and run once more with `PSIDE_PIN_PHASE=restore`. The baseline and restoration exercise the real transport and a disposable local test key. The two intervening starts must fail before either becomes available. Remove the disposable test directory afterwards. Never use a personal profile.

For the owner path, set `PSIDE_TEST_OWNER_DIR` to a disposable directory containing the exported `approved.json` for the test account `pinowner` and its distinct test-only `active.pem` and `owner.pem`. Run the phases `baseline`, change Vault, then `reject`, `active`, `approve`, `restart`. Restore the original bytes and run `reject`, `rollback`. Each phase is a new test process. The test verifies profile identities and uses in-memory or disposable credentials. Run the exporter's socket tests with `node --test pside/verified/owner.test.mjs`.

## Signed deployment directory (format 2)

The network operator enrolls a stable single-producer CFT chain with a dedicated P-256 verify-r1 signing key and a [deployment root in its headers](../../../../../doc/consensus/deployment-directory.md). The trust anchor comes from an independently trusted synchronized Unix socket. The serving endpoint and app content may be untrusted. Do not enroll from the public file server. The producer key must be exclusive to this chain because block signatures do not contain a separate chain ID.

On the operator machine, run from `rust/node/psibrowser` with an absolute socket path, a canonical host and optional port, and a new output file. The node must have `PSIBASE_DEPLOYMENT_PROOFS=1` enabled. Additional arguments identify entry points for legacy Supervisor import aliases. The tool follows their imports and the four core accounts. No app inventory or historical event receipts are needed.

```sh
node pside/verified/enroll.mjs "$SOCKET" "$AUTHORITY" "$DESTINATION" appstore accounts
```

Install the file before signing the application at `Contents/Resources/verified/<authority>.json`, replacing a port separator with an underscore. For testing, use an absolute `PSIDE_TRUSTED_CHECKPOINT` path. Treat the file and any legacy import maps as trusted policy. Refresh the enrollment after a change to those maps, the producer or consensus. A plain app update needs no new enrollment. A format 2 error never causes a retry using format 1 or an unverified URL.

### Subscribing to changes

Forward the WebSocket upgrade for `/native/deployments/stream` alongside the two binary GET routes. Verify the gateway allows a native WebSocket client without an Origin header and does not buffer the stream. A chain serving format 2 must support the signed feed. This mode fails closed if subscription or proof validation fails.

A new window receives a signed summary on the socket. It fetches membership proofs for Home, Supervisor, Vault and Common API before loading Home. Other app and code accounts are proven on demand. Each new published head carries a PSSZ frame with an empty or authenticated change proof. A changed root does not trigger another round of proof requests for every app. The Mac verifies the old and new roots from the same proof and reuses all unaffected claims. It makes no per-resource or periodic summary requests while subscribed. UI events have no power to establish a release or choose its files.

After a disconnect the client automatically resubscribes. A reset at the same root reuses the existing proofs. When the prior and current roots differ without a valid transition, it rechecks the accounts used in this session, including the core. A gap can reveal a currently changed account even if the server suppressed its notification. The feed establishes current state. If the same release was restored during the outage, an intervening release may not be reported.

The client persists the highest accepted block per trust profile. It verifies direct parent linkage at consecutive heights. Under the single dedicated signer assumption it accepts a gap after authenticating the new head and reconciling its root. It rejects rotation and unsupported consensus schemes. A trusted clock matters. Signed streaming requires a head no more than 15 seconds behind or 5 seconds ahead. After 8 seconds without a frame it stops using the stream and reconnects with bounded backoff. A server can withhold newer information inside the freshness window or deny service. A disconnected session cannot authorize new verified requests. A confirmed change to an active deployment replaces the running document with the local **Reopen Home** screen. Click it or press ⌘R to start a fresh process on the network.

### How a URL becomes a verified file

The private WebKit proxy classifies requests locally. It handles trusted built-in pages such as sign-in itself. It restricts recognized data endpoints, including PQL and dynamic listing media, to non-document destinations and a small MIME allowlist with nosniff and sandboxing. Other GETs must resolve from verified site metadata. Unknown paths can match a committed SPA fallback. They cannot fall through to server-supplied HTML. An arbitrary new dynamic page rendered by a service needs a trusted local template or an authenticated static shell.

For each first-opened app the client walks the folder metadata below its signed site CID and recomputes UnixFS links and the root. It fetches policy files, then checks file bodies only as requested. The server cannot choose redirects, CSP, encodings, entry points or MIME for these files. Client plugin Wasm is covered by the site tree. For published service, query, index and validator Wasm entries the client additionally verifies downloaded code against the deployed code hash. A node-local module has no on-chain code target.

A response from a live query is still data from the server. A verified app that deliberately compiles arbitrary data bytes as Wasm needs its own validation policy. The proxy cannot infer that intention. This does not authenticate transaction outcomes, generated data, external media or the correctness of the deployed software.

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
