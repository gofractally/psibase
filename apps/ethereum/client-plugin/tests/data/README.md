# What Ethereum's public nodes answered: the plugin's tests read it

Each file is a slice of what a public node answered on 21 December 2026,
fetched with `curl` (a `GET`, or a JSON-RPC `POST`, with no key and
nothing in the request but the question). `tests/evidence.rs` and
`tests/own.rs` read them; nothing else does. They are public data of
Ethereum's mainnet, and are no secret of anybody's.

| File | What it is | Asked of | How |
|---|---|---|---|
| `mainnet-finality.json` | Mainnet's finality update: beacon slot 15,923,904 (execution block 26,683,312) is final, signed at slot 15,923,973 by the sync committee of period 1943. Whole, as answered. | `ethereum-beacon-api.publicnode.com` | `GET /eth/v1/beacon/light_client/finality_update` |
| `mainnet-update-1942.json` | Mainnet's light-client update of period 1942, which names the committee of period 1943. Whole, as answered. | the same | `GET /eth/v1/beacon/light_client/updates?start_period=1942&count=1` |
| `mainnet-committee-1942.json` | Of the update of period 1941, only its `next_sync_committee`: the committee of period 1942. | the same | `GET /eth/v1/beacon/light_client/updates?start_period=1941&count=1` |
| `mainnet-headers.json` | Mainnet's execution blocks 26,683,310 to 26,683,312 (the last is the block the finality update proves), each as answered, with its lists (`transactions`, `withdrawals`, `uncles`) emptied: a header's hash does not read them. | `ethereum-rpc.publicnode.com` | `POST` `eth_getBlockByNumber(<number>, false)` |
| `mainnet-block-26683286.json` | Mainnet's execution block 26,683,286, the smallest of forty then (six transactions): `block` as above with its transactions' hashes kept, and `receipts`, every receipt of the block, each cut to what a receipts trie holds (`type`, `status`, `cumulativeGasUsed`, `logsBloom`, and of each log `address`, `topics`, `data`) and what names it (`transactionHash`, `transactionIndex`, `blockHash`, `blockNumber`). | the same | `POST` `eth_getBlockByNumber`, and `eth_getBlockReceipts(<number>)` |

The test `every_block_of_a_folder_of_real_blocks_has_the_root_its_header_names`
(`tests/evidence.rs`, not run by `cargo test`) holds the receipts trie to
whole blocks that are not kept here: a folder with `blocks.json` (one
batch's answers to `eth_getBlockByNumber`) and a `receipts-<number>.json`
for each (`eth_getBlockReceipts`), named by `ETH_REAL_BLOCKS`.
