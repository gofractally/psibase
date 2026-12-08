# Two chains and a carrier

gofractally/psibase#2448. How to run two local chains that can prove
their blocks to each other, and carry a message each way.

## What is run

| | Chain A | Chain B |
|---|---|---|
| Address | `https://chaina.lvh.me:8823` | `https://chainb.lvh.me:8825` |
| Node | one `psinode-rs`, producer `prod` | the same |
| Signing | A secp256k1 block key made at start: the node holds it (`--key`), the chain is booted with it (`--block-key`) | the same, another key |
| Consensus | BFT with the one producer (set after boot: a chain begins crash-tolerant, and is proven to another only under BFT) | the same |
| Packages | DevDefault, Merkle, Relay, RelayTest | the same |
| Range length | 8 blocks (`RANGE`), so a message's checkpoint comes within seconds | the same |
| Accounts | `prod` (the producer); `carrier` (accepts any sender: it signs nothing) | the same |

TLS is the developer CA of `PSIBASE_CA` (default `~/.psibase-dev-ca-lvh`),
which signs names under `lvh.me`.

## Start

```sh
BUILD=/Users/dlarimer/agents/app/relay-build      # the build tree
WORK=/tmp/relay/chains                            # must not exist, or be empty
packages/user/Relay/live/two-chains.sh $BUILD $WORK
```

It prints each chain's directory and PID. The PIDs are also in
`$WORK/a/psinode.pid` and `$WORK/b/psinode.pid`; each node's log is
`$WORK/<a|b>/node.log`.

## A message each way

```sh
packages/user/Relay/live/run.sh $BUILD $WORK
```

`rly-echo` on A sends to `rly-echo` on B and the other way; the carrier
registers each chain on the other with the proof that its producers
descend from its chain id, then posts each message's checkpoint and
delivers it.

## The carrier

```sh
export RELAY_CARRIER_CA=~/.psibase-dev-ca-lvh/ca.pem
$BUILD/carrier-target/aarch64-apple-darwin/release/carry \
    https://chaina.lvh.me:8823/ https://chainb.lvh.me:8825/ --as carrier
```

| Option | |
|---|---|
| `<sending chain> <receiving chain>` | One direction a process. Run a second, the other way round, for both |
| `--as <account>` | The account on the receiving chain that posts and pays |
| `--sign <key>` | A private key the account signs with. Without it nothing is signed, which an account that accepts any sender allows |
| `--channel <hex>` | The channel on the receiving chain. Without it: the endorsed channel of the sending chain, else its only one |
| `--register <name>` | Registers the sending chain first if the receiving chain has no channel for it. This is a decision to trust that chain's producers |
| `--once` | Carries what can be carried now and stops |
| `--every <seconds>` | Between rounds; 2 unless given |
| `--ca <pem>` | A certificate authority to trust; or `RELAY_CARRIER_CA` |

Build: `cd packages/user/Relay/carrier && CARGO_TARGET_DIR=$BUILD/carrier-target cargo build --release --target aarch64-apple-darwin`.

## Endorsing a channel

`relay.endorse(channel)` is sent by the chain's producers, the account
`producers+3`. On these chains the chain's own accounts answer to the
producer's block key, so the transaction is signed with it:

```sh
cd $BUILD && echo '[{"sender":"producers+3","service":"relay","method":"endorse","data":{"channel":"<hex>"}}]' |
    rust/release/psibase push -a http://chainb.lvh.me/ --proxy unix:$WORK/b/socket --sign $WORK/b/block.key -
```

## Accounts and signing

| Account | Signs with |
|---|---|
| `carrier`, and any account made with `psibase create -i <name>` | Nothing: it accepts any sender |
| `root`, `producers`, `producers+3`, `merkle`, `accounts` | The producer's block key, `$WORK/<a|b>/block.key` (`--sign`) |

A new account: `rust/release/psibase create -a http://chaina.lvh.me/ --proxy unix:$WORK/a/socket --sign $WORK/a/block.key -i alice`.

## Queries

Public, with no session:

```sh
curl -sS --cacert ~/.psibase-dev-ca-lvh/ca.pem https://relay.chainb.lvh.me:8825/graphql \
    -H 'Content-Type: application/graphql' \
    -d 'query { chainId chains { channel chain consensus changes endorsed anyOneProducer nextSeq } }'
curl -sS --cacert ~/.psibase-dev-ca-lvh/ca.pem https://merkle.chaina.lvh.me:8823/graphql \
    -H 'Content-Type: application/graphql' \
    -d 'query { identity { chain head irreversible range consensusState } }'
```

## Stop and restart

```sh
kill $(cat $WORK/a/psinode.pid)      # chain A's node
kill $(cat $WORK/b/psinode.pid)      # chain B's node
```

A node is started again with the command line in its `node.log`'s first
lines, the same directory and the same `--key` (`$WORK/<a|b>/block.key`):
a producer that starts without its key signs nothing.
