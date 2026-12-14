# Two chains and a carrier

gofractally/psibase#2448. How to run two local chains that can prove
their blocks to each other, and carry a message each way.

## What is run

| | Chain A | Chain B |
|---|---|---|
| Address | `https://rlya.lvh.me:8827` (`HOST_A`, `PORT_A`) | `https://rlyb.lvh.me:8829` (`HOST_B`, `PORT_B`) |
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
WORK=/tmp/relay/live                              # must not exist, or be empty
packages/user/Relay/live/two-chains.sh $BUILD $WORK
```

It prints each chain's directory and PID. The PIDs are also in
`$WORK/a/psinode.pid` and `$WORK/b/psinode.pid`; each node's log is
`$WORK/<a|b>/node.log`.

## What each channel is called

```sh
packages/user/Relay/live/names.sh $BUILD $WORK <clpsi>
```

Run INSTEAD of `run.sh`, on a pair not yet registered (it runs `run.sh`
itself). It names each network (`alphanet`, `betanetwk`), waits until each
name can be proven, has the carrier register and name each chain in one
transaction, shows `chains` on both, shows `publishName` refused, renames
chain A, and has the relay app's plugin prove the new name on chain B
from the terminal client (`described`, `set_name`). It ran on a fresh
pair on 2026-12-08: the channels read `alphanet` and `betanetwk` at serial
2 (serial 1 is the `network` Www's postinstall sets at boot), and after
the rename and `set_name` chain B's channel read `gammanet1` at serial 3.

## A message each way

```sh
packages/user/Relay/live/run.sh $BUILD $WORK
```

relay is given the HASH of a body, never the body. `rly-echo` on each
chain sends a message to `rly-echo` on the other and keeps the body,
which it answers to anyone (`relayBody`). The script:

| Step | |
|---|---|
| Registers each chain on the other | The carrier's `--register`, with the proof that the chain's producers descend from its chain id; and in the same transaction proves what the chain calls itself (its Branding service's name event), if that can be proven yet. Otherwise the channel is registered unnamed, and the carrier says so |
| Has `rly-echo` declare its channel | `rly-echo.listen(fromChain, channel)`: a message counts only on the channel its service declared |
| Sends a message each way | `rly-echo.send(toChain, toService, body, days)`; relay emits a record of 129 bytes with the body's hash |
| Has each received | The carrier posts `rly-echo.receive(channel, checkpoint, events, record, body)`, with the body from `relayBody` and the proof beside the transaction. rly-echo checks the body against the record's hash |
| Shows three refusals and a no-op | A wrong body (refused by rly-echo), the same carry again (nothing to do), a void before the message has expired (refused by relay) |

A message lives a day at least, and a live chain's clock cannot be moved:
its expiry, a void, the notice sent home and `notify` are shown on tester
chains (`cargo-psibase test -p rly-echo`), not here.

## The carrier

```sh
export RELAY_CARRIER_CA=~/.psibase-dev-ca-lvh/ca.pem
$BUILD/carrier-target/aarch64-apple-darwin/release/carry \
    https://rlya.lvh.me:8827/ https://rlyb.lvh.me:8829/ --as carrier
```

| Option | |
|---|---|
| `<sending chain> <receiving chain>` | One direction a process. Run a second, the other way round, for both |
| `--as <account>` | The account that posts and pays on the receiving chain (and, with `--void`, on the sending chain for the notices) |
| `--sign <key>` | A private key the account signs with. Without it nothing is signed, which an account that accepts any sender allows |
| `--register` | Registers the sending chain first if the receiving chain has no channel for it, and proves its name with it. This is a decision to trust that chain's producers. A channel is not named by whoever registers it |
| `--channel <hex>` | The channel on the receiving chain to prove messages for. Without it: the one each message's service has declared, else the one that chain endorsed |
| `--void` | Voids each message that has expired unaccepted by the receiving chain's clock, and carries the notice home |
| `--from-seq <n>` | The first message number to look at; 0 unless given |
| `--once` | Does what can be done now and stops. A message can be proven only from its checkpoint (the next block whose number is a multiple of the range length, 8 here): before that block the carrier says so and leaves it |
| `--every <seconds>` | Between rounds; 2 unless given |
| `--demonstrate wrong-body` or `void-early` | To show a refusal, not to carry: posts a receive with a byte added to the body, or a void of a message that has not expired |
| `--ca <pem>` | A certificate authority to trust; or `RELAY_CARRIER_CA` |

What it needs of the two chains, besides relay and merkle: the message's
service has declared a channel on the receiving chain (`relay.listen`),
and the sending service answers `relayBody(toChain, seq)`. Where either is
missing it says which and leaves that message.

Build: `cd packages/user/Relay/carrier && CARGO_TARGET_DIR=$BUILD/carrier-target cargo build --release --target aarch64-apple-darwin`.

## Endorsing a channel

`relay.endorse(channel)` is sent by the chain's producers, the account
`producers+3`. The producers' authority is proven by the producers'
accounts, and on these chains the one producer's account, `prod`, is on
auth-any (they are booted without an account key), so the transaction
needs no signature:

(The command is under [Fuel](#fuel): billing changes how it begins.)

## Accounts and signing

| Account | Signs with |
|---|---|
| `carrier`, and any account made with `psibase create -i <name>` | Nothing: it accepts any sender |
| `root`, `producers`, `producers+3`, `merkle`, `accounts` | What the producer's account `prod` signs with: nothing here (auth-any). The block key signs blocks and nothing else |

A new account: `rust/release/psibase create -a http://rlya.lvh.me/ --proxy unix:$WORK/a/socket -i alice`.

## Queries

Public, with no session:

```sh
curl -sS --cacert ~/.psibase-dev-ca-lvh/ca.pem https://relay.rlyb.lvh.me:8829/graphql \
    -H 'Content-Type: application/graphql' \
    -d 'query { chainId times { now voidWindow maxDays } chains { channel chain consensus changes endorsed anyOneProducer } }'
curl -sS --cacert ~/.psibase-dev-ca-lvh/ca.pem https://merkle.rlya.lvh.me:8827/graphql \
    -H 'Content-Type: application/graphql' \
    -d 'query { identity { chain head irreversible range consensusState } }'
```

## Fuel

Billing is on. An account pays for the transactions whose first action it
sends, so a new account needs fuel before it can send or carry:

```sh
cd $BUILD && rust/release/psibase create -a http://rlya.lvh.me/ --proxy unix:$WORK/a/socket -i alice
packages/user/Relay/live/fuel.sh $BUILD $WORK/a rlya.lvh.me alice
```

The chain's own accounts (`merkle`, `producers`, `producers+3`) hold no
fuel: a transaction of theirs begins with an action of `prod` that changes
nothing, `{"sender":"prod","service":"relay","method":"chainId","data":{}}`. So the endorsement above, as it is run:

```sh
cd $BUILD && echo '[{"sender":"prod","service":"relay","method":"chainId","data":{}},
  {"sender":"producers+3","service":"relay","method":"endorse","data":{"channel":"<hex>"}}]' |
    rust/release/psibase push -a http://rlyb.lvh.me/ --proxy unix:$WORK/b/socket -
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

Chains booted with `two-chains.sh` from `claude/relay-accept` at
`e6f044539f`; `run.sh` printed (ids and channels shortened here):

```
chain A: 000000026ef35d51…
chain B: 000000020acff021…
times on B: {"data":{"times":{"now":"1796753698","voidWindow":604800,"maxDays":22,"clockMargin":86400}}}
== each chain is registered on the other, and rly-echo declares its channel
registered chain 000000026ef35d51… as channel 9e9fcc8ea9bda664…
registered chain 000000020acff021… as channel e8317dce176a6f52…
rly-echo on B listens to A on: 9e9fcc8ea9bda664…
rly-echo on A listens to B on: e8317dce176a6f52…
== sending
the body rly-echo on A keeps for message 0: hello from chain A, message 0
== carrying A -> B, first with a WRONG BODY (rly-echo refuses it), then as it is
message 0 for rly-echo: not received: the receiving chain refused: service 'rly-echo' aborted with message: the body given is not the body of that message
message 0 on B after the wrong body: processed False
message 0 received by rly-echo
message 0 on B: processed True
== carrying A -> B again: nothing to do
== carrying B -> A
message 0 received by rly-echo
message 0 on A: processed True
== a void before expiry is refused by relay
message 1 for rly-echo: not voided: the receiving chain refused: service 'relay' aborted with message: the message has not expired: the service it is for can still accept it
```

The nodes of that run (pids 21546 and 22288, `/tmp/relay/live2`) were
stopped afterwards.

## Reading one chain's queries from a page of the other

Checked with curl, not with a browser. A query of `relay+1` or `merkle+1`
sent with an `Origin` of the other chain is answered with
`Access-Control-Allow-Origin: *`, and the preflight (`OPTIONS`, asking for
`POST` with `content-type`) with 200 and the same. Nothing was changed to
make it so. The identity gate was not on in this run: that these two hosts
answer a visitor with no session when it is on is tested on a tester chain
for `merkle` and rests on the same `http.setPublic` for `relay`.
