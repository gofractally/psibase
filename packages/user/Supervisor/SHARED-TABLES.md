# Shared client tables

A user who opens Home on two devices, signs in to the same account on the same chain and unlocks Vault can sync the Contacts address book and records in other apps’ explicitly shared tables. Both devices must be reachable at the same time. Supervisor transfers rows directly. Home receives progress and peer counts. Only Home needs to be open, with Vault unlocked. Contacts can stay closed on both devices. Local edits work offline and catch up on the next connection. A device that loses its only local copy before syncing has no backup on the chain.

## Privacy and identity

Each real device authenticates as the signed-in account. Supervisor calls Vault with the reserved Home key scope `device-sync-v1` to protect WebRTC introductions and bind connection descriptions to both participating sessions. This key is specific to the user. Pages cannot request access to this scope. Vault refuses the reserved Supervisor app identity. Peer discovery is scoped to that account. The transport requires a direct sign-in. Acting as another account does not enable its sync link. Supervisor checks Vault at handshake, on focus and every 30 seconds. Detecting a lock stops replication, including an existing connection. A lock on an already connected device can take until the next check to be detected. Switching accounts or roles disconnects the previous session.

In the PsiDE and clpsi multi-device lab each simulated user receives an independent nonextractable key for that run. Two Alice devices share Alice's test key. Carol has a separate key and a separate client store. This exercises the same link and row exchange without using a person's Vault credentials.

WebRTC protects records during transfer. Contacts keeps ordinary PSSZ records in Supervisor's IndexedDB on each device. This feature adds no encryption at rest. Applications storing private correspondence should keep their payloads sealed and verify them inside their existing trust boundary. An app selects the storage namespace inside its own broker-stamped identity. The same table name in another app addresses a separate table. Home sees only connection status and counts. A local database clear removes that browser's copy and metadata. It does not send a request to erase other devices.

## Choosing what to share

Use this mechanism for small, independent, account-owned records. Give each record a stable key. The row is the unit of conflict resolution. A collection serialized under one key would lose independent edits. Device IDs, encryption keys, pending requests, app permissions, authorization decisions, caches derived from chain state and local delivery queues stay local.

## Declaring an app-owned shared table

Declare a persistent PSSZ row in the owning plugin and give its table the literal name `shared/v1/<TableName>`. Register the row in the plugin export as usual. For example, an app could keep a separate encrypted letter per stable message ID.

```rust
table!(CachedLetter as "shared/v1/CachedLetter", persistent, Vec<u8>, |row| row.id.clone());
```

The suffix has 1–64 ASCII characters, starting with a letter and continuing with letters, digits or underscores. The app identity must satisfy the platform’s app-name rules. Extra slashes, path traversal and control characters are invalid. Use ordinary table calls, with conditional writes where the app relies on an earlier read. No service change, additional Rust API or app registration in Supervisor is needed for this namespace.

A committed write under this prefix opts that row into replication. The owning app defines and checks the PSSZ schema, the relationship between its key and row, and any sender authentication. Supervisor checks the authenticated account, chain, app and table names, frame structure, stamps, key size and value size. The bytes of custom rows remain opaque to Supervisor. The app must validate them before use. A custom table name never invokes a method in an app. A cold plugin reads the latest records at startup. Generic shared tables do not yet notify open plugin views automatically.

Generic shared data and stamps use a reserved physical namespace. Earlier literal tables with a matching name remain untouched in the local store. Adding a prefix does not move old records. An app migrating old data needs to explicitly validate and write each selected row from a distinct legacy source. Existing unprefixed tables remain local unless covered by a reviewed migration policy.

On reconnect, Supervisor discovers table names from committed stamps, including deletion stamps. IndexedDB uses key-only cursor seeks to skip the rest of each table. Memory backends enumerate allocated table names. A fresh device can receive an approved namespace without launching the owning plugin. A new shared table written during a connection travels through live updates.

## Existing Contacts records

The trusted policy in [device-policy.ts](ui/src/host/device-policy.ts) enables the existing unprefixed `contacts/Contact` table. Contacts keeps settings, permissions and suggestions local. Supervisor validates the canonical key, checks the PSSZ schema and verifies that the key belongs to the decoded row. A null value represents erasure under a valid key. A running Contacts plugin handles `shared_changed` by reading affected keys and notifying its views. Supervisor never starts an app to copy its rows.

A migration of another existing table would need its own explicit policy, validator, real plugin-produced test fixture and negative tests. Test simultaneous edits, deletion, catch-up after reconnect, locked Vault, another account, another chain and a second browser context. Check an open view and a cold launch.

## Future app declarations

A future signed package manifest could carry table names, PSSZ schemas, key projections, bounds, a policy revision and an explicit capability for live refresh. This would allow stronger host validation of app-defined rows and safe invalidation of running plugins. Supervisor would admit only declarations tied to the installed app and approved scope. Expanding the scope of an existing table needs a migration decision before any old records are offered. A domain-specific verifier still belongs to the app where schema validation alone cannot establish provenance.

## Storage and merge rules

[shared-store.ts](ui/src/host/shared-store.ts) retains rows under the existing chain, account, app, table and key scope. A host-only stamp consists of a per-key unsigned edit counter and a random 16-byte writer ID. Each local batch advances a touched key once. Conditional checks, writes and stamps commit together. Concurrent writers retry after a stamp conflict. An unsuccessful conditional batch publishes nothing. For explicitly registered legacy tables only, an initial paged pass adds stamps to pre-existing valid rows. Malformed legacy rows stay on their original device for repair. A later valid write to the same key joins the shared table.

For each key the larger counter wins. Equal counters use the lexicographically larger writer ID, independent of clock settings and message order. Two offline edits to the same row therefore select one whole version. An edit to a different key survives. Deleting a row keeps its stamp as a tombstone, so stale replicas cannot restore an older version. Tombstones are retained until the local store is erased. Removing them safely would require a device retirement or acknowledgement policy.

Supervisor contexts in one browser profile use the same IndexedDB. They broadcast invalidations with keys and no row values to the matching chain and account. The elected transport reads committed rows from that database. In-memory test devices have independent backends and do not share the invalidation bus.

## Transport

[device-home.ts](ui/src/host/device-home.ts) and [device-link.ts](ui/src/host/device-link.ts) handle discovery and authentication. Use [shared-sync.ts](ui/src/host/shared-sync.ts) only on an authenticated, reliable, ordered channel between devices of the same account. The protocol's identity check is additional validation. A peer claiming an account in a hello does not authenticate it.

- Each endpoint sends a PSSZ hello with protocol version 1, chain and account. Identity mismatch terminates the link before either side sends an inventory.
- Both sides compare a SHA-256 digest over ordered pages of keys and stamps. Matching digests skip inventory transfer. If the digests differ or Web Crypto is unavailable, both sides offer pages of up to 64 keys and stamps. The acknowledgement names the indices whose versions are missing or newer. Only the requested values travel. A null value represents a deletion and differs from an empty byte string.
- A receiver checks the envelope, policy, key, size and row validation before applying a batch. It acknowledges a delta after commit. Forwarding omits the sending link. Old or equal stamps do not cause new writes.
- Each side signals readiness after the initial exchange. Later writes send coalesced changes with one outstanding request per direction. The synced indication covers acknowledged work with connected peers. A disconnected device can still have unseen changes.
- Version 1 limits keys to 512 bytes, row values to 40 KiB and frames to 48 KiB. Reconnect scans local metadata. A mismatch adds a second pass and transfers key and stamp inventories in both directions. The process is linear in the number of retained keys, including tombstones. It omits unchanged row bodies.

## Performance

Each page uses a batched storage snapshot. Live changes read the affected keys without scanning the table. A synthetic test with 1,024 rows of 256 bytes used an IndexedDB sender, a memory receiver and direct transport in one browser. Across five alternating runs in fresh contexts, batching and the digest reduced median initial migration and copy time from 592 to 239 ms in Chromium and from 1,626 to 379 ms in WebKit. Clean reconnect traffic fell from 84,084 to 152 bytes for the short test identity. The digest adds work when a device missed edits. With one offline edit, median reconnect increased from 81 to 99 ms in Chromium and 71 to 105 ms in WebKit. These measurements exclude WebRTC, Vault, network delay and app-specific row validation.

## Adapting message history

**Mail.** The plugin fetches sealed outbox files through Files. It checks each sender against the source path and opens the boxes through Vault. A future shared cache could use an app-owned table such as `shared/v1/CachedLetter`. It should retain the sealed letter, stable ID and verifiable sender provenance. Preserve the receiver and sender checks before displaying anything. Use one record per read marker if read status is meant to follow the account. The existing account-wide read list and per-device first-seen timestamps have different merge requirements.

**Chat.** The plugin already reconciles original sealed envelopes, signed membership logs and state when both apps are active. A background transport could stage immutable encrypted history for the plugin to verify and replay at unlock. Copying the replay set or message chunks directly could suppress unprocessed messages or corrupt the local index. Leave device identifiers, key pins, pending sends and delivery bookkeeping local. Large payloads need bounded chunks or content references with explicit access and retention rules. A scalable history protocol also needs per-range summaries or checkpoints to avoid exchanging all retained IDs after a single offline edit.

## Tests

Run `yarn vitest run src/host/tables.test.ts src/host/shared-sync.test.ts src/host/shared-policy.test.ts` from the configured Supervisor UI workspace. The store tests exercise memory and IndexedDB adapters, including concurrent changes, context invalidation and a synthetic encrypted mail cache. The production Mail and Chat apps have not opted in. The policy tests check bytes produced by the Contacts Wasm plugin. Transport authentication and browser isolation require the separate multi-device lab.

## Reproducing the integration checks

From the Supervisor UI directory run `node test/home-device.mjs chromium` and `node test/home-device.mjs webkit`. These need esbuild, ws, playwright-core and matching installed browsers. Set `PLAYWRIGHT_CORE` to the driver path if using a separate SDK. The test generates disposable Vault credentials, runs an HTTP and WebSocket fixture bound to loopback and uses independent browser contexts, the real Vault operations, Supervisor's WebRTC transport, IndexedDB and Home's status renderer. It verifies two tabs, a wrong key, a locked Vault, a second sealed table and a third user. It does not use a production node or personal credentials.

To stage a development SDK, run `node test/build-lab-host.mjs <SDK>/sdk/live-host.mjs` here. From the standalone PsiDE checkout run `node tools/build-device-sync.mjs <psibase-checkout> <SDK>/sdk/device-sync.mjs`. The two modules must use matching table code. Rebuild the test chain from the same PsiDE checkout with the live feature. Use the SDK packaging process to refresh compressed copies and their decoded hashes. These inputs are for the trusted test host and stay outside the application being tested.

Use the Contacts repository's `tests/devices.users.json` in the Tests tab or through `clpsi pside test <contacts> --sdk <SDK> --suite tests/devices.users.json --browser webkit`. This companion test exercises the real application Wasm with separate simulated clients and disposable account credentials.
