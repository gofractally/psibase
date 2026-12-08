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
| Accounts | `prod` (the producer; it holds the treasury); `carrier` (accepts any sender: it signs nothing; it has fuel) | the same |
| Billing | On, as DevDefault boots it: a transaction is paid for by the sender of its first action | the same |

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
delivers it: the message then waits in `relay`'s inbox for `rly-echo`.
The carrier calls no service. `rly-echo.receive(channel, seq)`, sent by
anyone, takes the message out of the inbox; the script sends it and
prints the inbox before and after.

A service's inbox on a channel holds 256 messages unless the service set
another limit for itself. A message for a full inbox is not delivered;
the carrier prints `the receiver's inbox is full: N waiting of limit L`
and, without `--once`, tries again later.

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
| `--once` | Carries what can be carried now and stops. A message can be proven only from its checkpoint (the next block whose number is a multiple of the range length, 8 here): asked once before that block, the carrier says "waiting", carries nothing and ends; it must be asked again. Without `--once` it asks again by itself |
| `--every <seconds>` | Between rounds; 2 unless given |
| `--ca <pem>` | A certificate authority to trust; or `RELAY_CARRIER_CA` |

Build: `cd packages/user/Relay/carrier && CARGO_TARGET_DIR=$BUILD/carrier-target cargo build --release --target aarch64-apple-darwin`.

## Endorsing a channel

`relay.endorse(channel)` is sent by the chain's producers, the account
`producers+3`. On these chains the chain's own accounts answer to the
producer's block key, so the transaction is signed with it:

(The command is under [Fuel](#fuel): billing changes how it begins.)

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

## Fuel

Billing is on. An account pays for the transactions whose first action it
sends, so a new account needs fuel before it can send or carry:

```sh
cd $BUILD && rust/release/psibase create -a http://chaina.lvh.me/ --proxy unix:$WORK/a/socket --sign $WORK/a/block.key -i alice
packages/user/Relay/live/fuel.sh $BUILD $WORK/a chaina.lvh.me alice
```

The chain's own accounts (`merkle`, `producers`, `producers+3`) hold no
fuel: a transaction of theirs begins with an action of `prod` that changes
nothing, `{"sender":"prod","service":"relay","method":"chainId","data":{}}`,
and is signed with the block key. So the endorsement above, as it is run:

```sh
cd $BUILD && echo '[{"sender":"prod","service":"relay","method":"chainId","data":{}},
  {"sender":"producers+3","service":"relay","method":"endorse","data":{"channel":"<hex>"}}]' |
    rust/release/psibase push -a http://chainb.lvh.me/ --proxy unix:$WORK/b/socket --sign $WORK/b/block.key -
```

## Stop and restart

```sh
kill $(cat $WORK/a/psinode.pid)      # chain A's node
kill $(cat $WORK/b/psinode.pid)      # chain B's node
```

A node is started again with the same directory, host, ports,
certificate and `--key` (`$WORK/<a|b>/block.key`), as `two-chains.sh`
starts it: a producer that starts without its key signs nothing. Booting
again (a new directory) makes a new chain with a new chain id: the other
chain's channel for the old one is then of no use.

`CHAINS=a` or `CHAINS=b` boots one of the two. BOOTING A CHAIN AGAIN
GIVES IT A NEW CHAIN ID: the other chain's channel for the old id, and
any bridge vault or wrapped token made for it, are then dead. They are
not carried over.

## The run of 2026-12-08

Chains booted with `two-chains.sh` from `claude/relay`; `run.sh` printed:

```
chain A: 0000000213f47d52485b405fa59c91979c665b3e85da60c160a43c7e004862fc
chain B: 000000020278d8b5e1d7f6cbdacf4d01ac60aee98d6b5ced047a7759f2dc21d9
== sending
A has sent to B: 1
B has sent to A: 1
== carrying A -> B (registers chain A on chain B if it is not)
registered chain 0000000213f47d52485b405fa59c91979c665b3e85da60c160a43c7e004862fc as channel 49d591885ea529107f05d76badeb72acfbc29339e2867dbac6a2cee11f3ab4c7
delivered 1 message(s) of block 534 under checkpoint 536
== carrying B -> A
registered chain 000000020278d8b5e1d7f6cbdacf4d01ac60aee98d6b5ced047a7759f2dc21d9 as channel bedcff2f847d33ffd305b3f4609516f7ca8f34f7f100ceb82e5ad2c38e31c830
delivered 1 message(s) of block 243 under checkpoint 248
```

Then, by hand:

| | The chain answered |
|---|---|
| The carrier again, nothing left to carry | Nothing posted; exit 0 |
| `relay.deliver` with no claim | "the transaction carries no events claim that names the range root held for that checkpoint" |
| `relay.checkpoint` with no claim | "the transaction carries no checkpoint claim for that channel's chain" |
| `relay.register` with no claim | "the transaction carries no claim that these producers descend from that chain id" |
| A second message, carried before its checkpoint block | "waiting: the checkpoint after the event's block has not been produced yet (checkpoint 640)"; nine seconds later: "delivered 1 message(s) of block 636 under checkpoint 640" |

The PIDs of that run: chain A 41109 (`/tmp/relay/chains/a`), chain B 62539
(`/tmp/relay/chains/b`).

## Reading one chain's queries from a page of the other

Checked with curl, not with a browser. A query of `relay+1` or `merkle+1`
sent with an `Origin` of the other chain is answered with
`Access-Control-Allow-Origin: *`, and the preflight (`OPTIONS`, asking for
`POST` with `content-type`) with 200 and the same. Nothing was changed to
make it so. The identity gate was not on in this run: that these two hosts
answer a visitor with no session when it is on is tested on a tester chain
for `merkle` and rests on the same `http.setPublic` for `relay`.
