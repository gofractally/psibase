# What Ethereum's public nodes answered: the plugin's tests read it

Each file is a slice of what a public node answered on 21 December 2026
(the last on 22 December), fetched with `curl` (a `GET`, or a JSON-RPC
`POST`, with no key and nothing in the request but the question).
`tests/evidence.rs` reads them; nothing else does. They are public data
of Ethereum's mainnet, and are no secret of anybody's.

| File | What it is | Asked of | How |
|---|---|---|---|
| `mainnet-finality.json` | Mainnet's finality update: beacon slot 15,923,904 (execution block 26,683,312) is final, signed at slot 15,923,973 by the sync committee of period 1943. Whole, as answered. | `ethereum-beacon-api.publicnode.com` | `GET /eth/v1/beacon/light_client/finality_update` |
| `mainnet-update-1942.json` | Mainnet's light-client update of period 1942, which names the committee of period 1943. Whole, as answered. | the same | `GET /eth/v1/beacon/light_client/updates?start_period=1942&count=1` |
| `mainnet-committee-1942.json` | Of the update of period 1941, only its `next_sync_committee`: the committee of period 1942. | the same | `GET /eth/v1/beacon/light_client/updates?start_period=1941&count=1` |
| `mainnet-headers.json` | Mainnet's execution blocks 26,683,310 to 26,683,312 (the last is the block the finality update proves), each as answered, with its lists (`transactions`, `withdrawals`, `uncles`) emptied: a header's hash does not read them. | `ethereum-rpc.publicnode.com` | `POST` `eth_getBlockByNumber(<number>, false)` |
| `mainnet-block-26683286.json` | Mainnet's execution block 26,683,286, the smallest of forty then (six transactions): `block` as above with its transactions' hashes kept, and `receipts`, every receipt of the block, each cut to what a receipts trie holds (`type`, `status`, `cumulativeGasUsed`, `logsBloom`, and of each log `address`, `topics`, `data`) and what names it (`transactionHash`, `transactionIndex`, `blockHash`, `blockNumber`). | the same | `POST` `eth_getBlockByNumber`, and `eth_getBlockReceipts(<number>)` |
| `mainnet-receipts-26685878.json` | Five receipts of mainnet's execution block 26,685,878 (86 transactions), one of each kind that block holds: at place 58 one from before receipts had a type, at 56 one of type 2, at 50 one of type 3, at 17 one of type 4, at 71 one of type 4 that failed. `block` as in `mainnet-headers.json`; of each receipt its `place`, the `receipt` cut as above, and `nodes`: the nodes of the block's receipts trie that prove it, from the root down. No receipt of type 1 was in the four blocks asked for. | the same | the same two questions; the nodes are written by the test `keeps_receipts_of_a_real_block_with_the_nodes_that_prove_them`, which builds the trie of all 86 receipts and holds its root to the header's first |

The test `every_block_of_a_folder_of_real_blocks_has_the_root_its_header_names`
(`tests/evidence.rs`, not run by `cargo test`) holds the receipts trie to
whole blocks that are not kept here: a folder with `blocks.json` (one
batch's answers to `eth_getBlockByNumber`) and a `receipts-<number>.json`
for each (`eth_getBlockReceipts`), named by `ETH_REAL_BLOCKS`.
On 22 December 2026 it held four whole blocks of that day (26,685,857,
26,685,878, 26,685,896 and 26,685,927: 383 receipts, 61 of them from
before receipts had a type, 302 of type 2, 8 of type 3, 12 of type 4,
five of them failed): every root was its header's.
