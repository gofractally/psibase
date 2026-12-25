# Tickets

Tickets is an independent Psibase app. Its package installs the `tickets` service, query service, client plugin, web and terminal views, `verify-tkt` and a Psibase App Store listing. The listing includes the icon, feature banner, five phone screenshots, dependencies, profile, description and terms.

## Before you go offline

1. Open the installed Psibase PWA on the phone you will bring. While online, add **Tickets** from the App Store. If Home just updated, close and reopen the PWA while you still have service.
2. Buy or accept the ticket. Keep offline preparation enabled, set a ticket passcode and approve the requested actions. For an existing ticket, open **My tickets** and choose **Prepare for offline entry** or **Unlock and save**. Wait for **Ready offline** on that ticket.
3. Test before leaving. Close Psibase, enable airplane mode, launch Psibase again and choose **My Tickets**. Unlock, choose **Show entry code** and check that **Refresh code** works. Only the Usher needs connectivity at the door.

The displayed code expires after 60 seconds. Refresh makes a new signed code locally. Any earlier copy can still be used until it expires or the ticket is consumed or invalidated. Show the screen only to the Usher. The phone needs an accurate clock.

Home saves the last confirmed state on this device. A transfer, resale listing, device change or check-in elsewhere may have invalidated it since. The network decides whether to admit. Moving a pass to another device invalidates the old binding. Signing out, changing accounts, clearing site data or browser storage eviction can require preparing tickets online again. The web app and a browser tab can have separate storage. Always prepare in the installed PWA.

## Host an event

In Wallet, open **Details and settings** for each payment token and enable **Take payments of this token in automatically**. Sellers need immediate deposits to settle a sale. Under **Organize**, select **Create**. Enter a title, venue, entry window, sale opening time, total capacity and Markdown brochure. Add one to eight alternative token prices. Each buyer chooses one. Review the time zone and terms before publishing. Appoint or remove individual Ushers from the event page.

Under **My tickets**, owners can offer a ticket to a specific account or put it up for resale. An outstanding offer pauses admission. Withdraw it and sync the pass again to use it. An admission leaves the owner with a used NFT stub.

## Work the door

Open **Check in**, pick the event and select **Start camera**. Allow camera access in Home and the browser. If Home reopens the page with the new permission, press **Start camera** again. Keep this device online. Wait for **Admit one** before admitting a person. If the connection drops, verify the outcome before moving on. A previous admission, a rejected code or an unknown result is never a new admission.

## How it works

- The browser uses prepared PQL selections under `ui/src/queries`. The client plugin maintains the authorized live view for the signed-in account from bounded snapshots and service events. It resolves token names and precision through Wallet. The page reads those live answers and invokes typed actions. The service rechecks availability, sale time, revision, exact price and ownership at execution.
- NFT tracks title. A purchase combines settlement, NFT delivery and any requested admission binding in one transaction. The NFT plugin handles the targeted approval for receipt. Wallet authorizes the amount. The NFT movement callback updates the ticket revision and controls eligibility even when movement originates outside Tickets.
- [Home](../Home/README.md#offline-passes) caches the shell and holds the pass display, QR encoder, encrypted ticket details and nonextractable device signing key. A ticket passcode locks the local display. The browser profile and Home origin must be trusted. Tickets registers the SHA-256 digest of the compressed P-256 public key. Home never shares the private key with the app or scanner.
- The QR carries 72 raw bytes. The first two fields are the NFT number and Unix issue second, both little-endian u32. The remaining 64 bytes are a canonical P-256 signature. The signed message includes the domain, the current context digest and the issue second. The digest binds the chain, service, event, NFT, holder, revision and key commitment.
- The Usher's plugin reconstructs the public key matching the commitment and attaches the claim and proof to the Usher's transaction. The verifier checks the proof. The service checks the current binding, eligibility, appointment, event and entry window and atomically marks one admission. The issue time may be up to five seconds ahead of chain time. A code exactly 60 seconds old is expired.
- With `psibase.json` at the root of the installed app folder, the file service reads the page, assets and content policy from `site/`. The client, CLI and App Store files remain at the folder root. Keep the manifest's policy in sync with `site-settings/_csp`.

## Compare the Rust and C++ ledgers

Open **Tickets** in PsiDE and choose **Application**. Select **Rust** or **C++** under **Service implementation**. Build each version and use **Test UI** to run the same checkout and admission flow. The project keeps both implementations together. Each build installs one ledger on the `tickets` account.

| Source | Role |
| --- | --- |
| `services/tickets.rs`, `services/tickets.cpp` | Alternative implementations of event sales, NFT transfers, resale and admission |
| `services/tickets_tables.rs` | Shared table records and indexes |
| `services/tickets.hpp`, `services/tickets_bridge.rs`, `services/tickets_host.rs` | C++ bindings to the Rust SDK for dispatch, serialization, database operations, service calls and cryptography |
| `services/tickets_query.rs`, `services/verify_tkt.rs` | Query and admission proof services |
| `shared/`, `client/`, `cli/`, `tests/` | Types and API, client plugin, terminal UI and tests |

The native Cargo manifests select the Rust service. Keep the manifest directories in place so Cargo package names and dependencies remain stable. PsiDE's Tickets project adds a locked compiler environment and the C++ link step. From the PsiDE SDK directory, set `implementation` in `examples/tickets/pside.json` to `rust` or `cpp` and run the following commands with a separate output directory for each version.

```sh
./bin/clpsi pside build examples/tickets --out ../tickets-build --sdk "$PWD"
./bin/clpsi pside verify ../tickets-build --sdk "$PWD"
```

Use `node test/tickets-parity.mjs ../rust-build ../cpp-build` from the SDK directory to compare the two release directories. The check installs each set of services into a fresh browser test chain and compares published schemas, transactions, visibility and events.

## Build and test

Use the Psibase checkout's normal configured build with the Home, Nft and Tickets targets. CMake prepares the page queries from the client schema and builds the client and CLI modules before packing. Deploy the matching Home and Nft packages alongside Tickets. Home supplies offline access and the camera permission prompt. Nft supplies the per-purchase approval.

The test entries are `Tickets-ui-tests`, `Tickets-client-tests` and `rs-test-Tickets`. The service tests include a client-state audit comparing live answers with the query service. See [Home's offline browser test](../Home/README.md#offline-passes) for the separate cold start and passcode checks.

For a browser run against a disposable HTTPS apps-demo chain, set `PSIBASE_HOST` to its local host ending in `.localhost`, `PSIBASE_CA` to its certificate directory, `PLAYWRIGHT_CORE` to a project with playwright-core and optionally `CHROME` to the browser executable. From the checkout root, run the following command with the demo port.

```sh
node packages/user/Tickets/ui/e2e/live.mjs "$PORT"
```

The test creates two accounts, installs from the store, publishes an event, buys through NFT and Wallet, closes the holder browser, reopens offline, refreshes the QR and scans it twice. It uses software passkeys and a camera feed made from the displayed code. All service requests and transactions use the demo chain.
