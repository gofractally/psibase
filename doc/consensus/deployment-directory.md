# Deployment directory

A client needs to answer “which site and code are deployed now for this account?” A historical SiteSet or CodeSet receipt can authenticate an old deployment even after it has been replaced. The signed state commitment below answers the current deployment question at one particular block. It covers no ordinary application tables, balances, files outside the site's subtree or RPC answers.

## Activation

A new Rust producer selects the protocol at genesis with `PSIBASE_DEPLOYMENT_GENESIS=1`. A follower takes the mode from genesis. Later blocks must retain that mode. The [header](header-v2.md) appends an optional 32-byte `deploymentRoot` after `deltaSet`. When absent, legacy header bytes and IDs are unchanged. When present, the block ID and producer signature commit to the root. The actual size increment depends on the preceding optional fields. In the benchmark, an ordinary header with a previous delta grows from 209 to 249 bytes.

Use only on an isolated new chain whose producers and followers implement this protocol. The C++ header codec can read and hash the field. C++ block production does not maintain the tree. An existing chain needs a coordinated protocol upgrade with a deterministic initial build of the tree. Changing a running node's environment cannot activate it.

This allocation requires a fresh chain. Earlier experimental deployments used the exact root key `00 1e 00` in native table 30. Both nodes reject a store with that root on open, before replacing the head cache. Table 30 now holds recent blocks, whose keys always include a slot byte. The deployment root is `00 21 00` in table 33. Renaming an old table would change committed state and historical deltas.

## Keys, values and hashing

Use the unsigned 64-bit account number directly, including the subaccount. At each fork split the remaining keys on their most significant differing bit. Suppress unary nodes. All hashes use SHA-256, with the following preimages given in concatenation order. A prefix byte or bit index below is one byte.

| Node | Preimage |
|---|---|
| Empty tree | `0x42` |
| Account | `0x40`, unsigned little-endian account, 32-byte site digest, 32-byte code hash, VM type, VM version |
| Fork | `0x41`, bit index, left hash, right hash |

Index 0 is the least significant bit and 63 is the most significant. A zero bit goes left. A missing site or code has a zero digest and missing code uses zero VM fields. An account missing both is absent. Inserting a key splits the first divergent path. Removing its final deployment deletes the leaf and promotes its sibling over the old fork. No slot allocator, tombstones, secondary account index, or precomputed proof lists are needed.

Native table 33 contains ordinary versioned database rows. The table prefix is a big-endian u16. Suffix 0 stores a 41-byte root reference in a nonempty tree. Suffix 1, prefix length and the big-endian 64-bit key prefix (unused bits zero) identify a node. Leaf length 64 is followed in the value by the two digests and VM bytes. A fork stores two references in left/right order. Each reference encodes the big-endian prefix, its length, and the hash. For N positive entries there are N leaves and N−1 forks plus one root row. Logical key and value bytes total `78*N + 94*(N-1) + 44`. Storage engine bookkeeping, retained history and block deltas are additional costs.

## Block execution

The executor records candidate accounts on puts and removals to the primary native Code table and the Files (`ipfs`) root table. It rereads final rows once per candidate in account order before generating the block ID. A discarded transaction can contribute a redundant candidate. Only a change to the final committed value changes a leaf. A file edit outside `/site` can trigger a check but leaves the tree unchanged. A block with no candidates carries its previous root forward.

The Files ABI used here is the root primary key `(ipfs, 5u16, 0u8, account)` with the root row's folder digest, then `(ipfs, 102u16, digest)` and its immutable PSSZ StoredFolder entry named `site`. The site uses the DAG-PB folder CID digest. Changes to those layout or immutability rules require a coordinated change to this protocol. Any additional way to change deployments must feed the same block-level computation. Server code hashes come from native CodeRow records. Only the immutable code bytes and VM identity are committed, independently of service flags or permissions.

The node writes the tree into the block's revision, using the same fork and undo machinery as the other objective tables. Full reexecution recomputes the commitment. Restore and delta paths check root agreement and enforce the header mode. A proof request reads the header, signature and path from one revision and verifies the path before serving it.

## Public read interface

Set `PSIBASE_DEPLOYMENT_PROOFS=1` on the serving node. This is separate from the consensus setting. Both reads are public and need no local administrative header.

| GET with `Accept: application/pssz` | PSSZ result |
|---|---|
| `/native/deployments` | Chain ID, canonical packed header without authCode, block signature, absent proof |
| `/native/deployments/<account>` | Same envelope plus the leaf, 64-bit fork mask and sibling hashes in bottom-up order |

See [wire types](../../rust/node/psinode-http/src/deployment_wire.rs) and the [path verifier](../../rust/psibase/src/deployments.rs). No branch direction flags are needed. Consume each set bit from low to high, using that account bit and the next sibling to compute the parent. The count must match exactly. Reject mismatched accounts, absent leaves, malformed frames, a wrong root and untrusted headers. A 404 denies delivery and does not prove absence. JSON is available for inspection and enrollment on a trusted operator socket.

The [Mac verifier](../../rust/node/psibrowser/pside/verified/README.md) verifies producer trust, freshness and rollback before using the commitment. An app's query service is outside that trust bootstrap. Applications still use PQL for ordinary queries. See the [paired signed-chain benchmark](../../programs/psinode/tests/deployment_benchmark.md).

## Authenticated deployment events

The same proof endpoint offers a push-only WebSocket. Upgrade `GET /native/deployments/stream` with standard WebSocket version 13. A plain GET at that path still requests the account named `stream`. Use TLS on the public network and preserve the WebSocket upgrade through the gateway. No application bearer, node administration token or client input is needed.

Each binary message is a canonical PSSZ `Update`. Its `head` is a signed summary with no account proof. The initial message omits `before` and has no transition bytes. Later messages carry the previous deployment root in `before`. While there are subscribers the HTTP node retains a single prior revision and generates a shared message on publication. It releases that revision when the last subscriber leaves. Slow viewers have bounded queues and are disconnected individually. There is no per-viewer database scan or list of watched accounts on the node.

1. Verify the producer, chain, consensus, block ID, height, time, signature and finality assumption before accepting a head. Reject non-advancing stream frames. A valid signature alone cannot establish that the server has delivered the newest block.
2. Match `before` against the last accepted root. An unchanged root requires an empty transition. Otherwise verify the change proof against both roots. A missed transition, corrupt proof or broken socket suspends ordinary requests while the client reconnects. An explicit reset with no transition permits **no** inference of unchanged membership under a different root.
3. Compare the authenticated changed accounts to the accounts used by the running session, including published server modules. Retain the claims for unchanged accounts. Discard affected claims and require reopening an affected session before mixing releases. A reset across a changed root needs fresh proofs for active accounts. Without a change the existing claims are still valid.
4. At cold start, establish the current signed root and prove the core accounts before serving Home. Prove each additional app on demand. Reconnecting verifies the current state. An intermediate release that was already reverted to the same bytes during a disconnection is outside a net-change proof. Replay the intervening history for a complete release audit.

The proof is a preorder traversal of the union of the two compressed radix trees. A shared subtree contributes one digest to both roots. Divergent branches are expanded only where needed. Reconstruct the left and right children in each revision separately and collapse any single-child forks. A changed leaf exposes its account and both committed values. The verifier requires strictly ordered accounts, valid branch positions, no trailing bytes and both expected digests. Hiding a changed account as a single shared digest cannot reconstruct both authenticated roots.

| Tag byte | Following fields |
|---|---|
| 0 through 63 | Fork bit, encoded by the tag itself, followed by left and right subtrees |
| 64 | One shared 32-byte hash |
| 65 through 79 | Little-endian account number followed by the fields selected by the low four bits, in order of old site, old code plus VM, new site, new code plus VM |

The maximum proof is 512 KiB. If the node has no usable prior revision or the transition exceeds that bound it sends a signed reset. No change to consensus, to header size, or to state storage is needed for this feed. This uses the existing signed deployment commitment. The stream does not depend on the historical Merkle event index or trust an unsigned UI event list.

## Event retention

Current deployment proofs do not read historical event rows. The benchmark keeps the existing events enabled in both arms. It measures the incremental cost of the tree. Historical audit, relays, event subscribers and older clients may still require those events. Removing events or pruning their receipts would be a separate compatibility decision.
