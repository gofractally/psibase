# A bridge demo you can run

**The pair lives under `/tmp`: a restart of the machine removes it.** Then boot a new pair (see "Stopping the pair").

gofractally/psibase#2449. Two chains are running on this machine with the
bridge of this branch (`claude/bridge-accept`) and the relay that proves
a hash. A token goes from one to the other and back, from a terminal.

## The two chains

| | Chain A | Chain B |
|---|---|---|
| Address | https://brga.lvh.me:8831 | https://brgb.lvh.me:8833 |
| Directory (socket, block key, logs) | `/tmp/bridge/chains/a` | `/tmp/bridge/chains/b` |
| Process | PID in `/tmp/bridge/chains/a/psinode.pid` | PID in `/tmp/bridge/chains/b/psinode.pid` |
| Chain id | `00000002d1d89a6c44c8a95745d71474f5241666bc48e6a0b3701836548d0de2` | `00000002353017e637e18e29a5e3393a02034c270d5d982a768fff56b222de40` |

Each is one `psinode-rs` node (this tree's build) with one producer
`prod` that signs, under BFT, booted as DevDefault with Merkle, Relay and
Bridge. Each chain is registered on the other and each chain's producers
have endorsed the channel for the other.

**Accounts**, on both chains: `alice`, `bob` and `carrier` (and `dave` on
A, `carol` with a key on B, for section 3). The first three have no
keys: they accept any sender, so the command line tool pushes as them
through the chain's socket with no signature. All have fuel.

**What is there now.** Token 3 on chain A (two decimal places; `alice`
holds it) is the demo's token; its wrapped token on chain B is token 2.
850 hundredths are locked on A: 750 wrapped on B, and 100 on their way
to `nosuchacct`, an account that does not exist on B. (The commands of
section 2 were tried once as written, so alice has 1.00 in her deposit
on A; the numbers you see go on from there.) Token 2 on chain A
has 10.00 locked that nobody has carried yet (transfer number 0): you
can carry it yourself, below. Token 5 on chain A is dave's, for section 3: 2.00
locked behind 2.00 of wrapped token 3 on B, which carol holds.

## 1. Run the whole thing again

```
cd /Users/dlarimer/agents/app/bridge
A=https://brga.lvh.me:8831 B=https://brgb.lvh.me:8833 \
DIR_A=/tmp/bridge/chains/a DIR_B=/tmp/bridge/chains/b \
BUILD=/Users/dlarimer/agents/app/bridge-build \
CARRY=/Users/dlarimer/agents/app/bridge-build/carrier-target/aarch64-apple-darwin/release/carry \
packages/user/Bridge/live/demo.sh
```

About two minutes. It makes a new token on A each time and prints, after
every step, what each chain shows and the line

`INVARIANT HOLDS: locked … = wrapped supply … + on its way there … + on its way back …`

What you will see, step by step:

| Step | What is printed |
|---|---|
| 1 | A new token on A, 1000.00 minted to alice |
| 2 | One transaction: 10.00 locked for B. The transfer's body, in hex, from the bridge's own event; and what B's bridge would do with it: `received` |
| 3 | The carrier brings the true proof with a WRONG body: `not received: … this is not the transfer that was sent`. Nothing moves |
| 3b | The carrier brings the body from A's bridge: `message N received by bridge`. 10.00 wrapped is in bob's deposit on B |
| 4 | Bob takes it into his balance (a second transaction) |
| 5 | Carried again: nothing happens |
| 6 | Bob sends 4.00 back: taken into the bridge's pool on B, not burned (the issued total stays 1000) |
| 7 | The carrier takes it to A: 4.00 released from the vault; alice takes it |
| 8 | 1.00 to an account that does not exist on B: `its receiver is not an account here`. It stays locked, on its way |
| 8b | It has not expired: relay refuses to void it |
| 9 | Two refusals of `send`, in the service's words |

## 2. Send a transfer yourself

Paste this once in a terminal; the commands after it use it.

```
BUILD=/Users/dlarimer/agents/app/bridge-build
PAIR=/tmp/bridge/chains
ID_A=00000002d1d89a6c44c8a95745d71474f5241666bc48e6a0b3701836548d0de2
ID_B=00000002353017e637e18e29a5e3393a02034c270d5d982a768fff56b222de40
export RELAY_CARRIER_CA=$HOME/.psibase-dev-ca-lvh/ca.pem
on_a() { "$BUILD/rust/release/psibase" "$@" -a http://brga.lvh.me/ --proxy unix:$PAIR/a/socket; }
on_b() { "$BUILD/rust/release/psibase" "$@" -a http://brgb.lvh.me/ --proxy unix:$PAIR/b/socket; }
ask() { curl -sS --cacert "$RELAY_CARRIER_CA" -H 'Content-Type: application/graphql' --data "query { $2 }" "https://$1/graphql"; echo; }
carry() { "$BUILD/carrier-target/aarch64-apple-darwin/release/carry" "$@"; }
```

**Send.** Alice sends 2.50 of token 3 to bob on chain B, to be received
within a day. One transaction: into her deposit at the bridge, and
`send`. Amounts are in hundredths.

```
on_a push - <<JSON
[{"sender":"alice","service":"tokens","method":"transfer","data":{"token_id":3,"from":{"trustee":"alice","beneficiary":"alice","kind":0,"tag":""},"to":{"trustee":"bridge","beneficiary":"alice","kind":16,"tag":""},"amount":{"value":250},"memo":"to send to chain B","data":"","flags":0,"terms":0}},
 {"sender":"alice","service":"bridge","method":"send","data":{"token":3,"amount":{"value":250},"toChain":"$ID_B","receiver":"bob","days":1}}]
JSON
ask relay.brga.lvh.me:8831 "sent(toChain: \"$ID_B\")"
ask bridge.brga.lvh.me:8831 "vault(token: 3, chain: \"$ID_B\")"
```

`sent` answers how many transfers A has sent to B: yours is that number
less one (call it N). `vault` has grown by 250.

**What the transfer says.** Relay has only its hash; the bridge answers
the body to anyone:

```
ask bridge.brga.lvh.me:8831 "relayBody(toChain: \"$ID_B\", seq: \"N\")"
```

**Carry it.** Anyone can; here bob does. The carrier fetches the proof
and the body from A and calls the bridge's `receive` on B. A transfer
can be proven a few seconds after it is sent: if it prints nothing for
your number, run it again.

```
carry https://brga.lvh.me:8831/ https://brgb.lvh.me:8833/ --as bob --from-seq N --once
```

It prints `message N received by bridge`. Run it a second time: nothing.

**Take it into the balance.** What arrived is in bob's deposit at the
bridge on B. A second transaction: accept the wrapped token, and out of
the deposit.

```
on_b push - <<JSON
[{"sender":"bob","service":"tokens","method":"accept","data":{"token_id":2}},
 {"sender":"bob","service":"tokens","method":"transfer","data":{"token_id":2,"from":{"trustee":"bridge","beneficiary":"bob","kind":16,"tag":""},"to":{"trustee":"bob","beneficiary":"bob","kind":0,"tag":""},"amount":{"value":250},"memo":"received from chain A","data":"","flags":0,"terms":0}}]
JSON
ask bridge.brgb.lvh.me:8833 "supply(localToken: 2)"
```

`supply` on B has grown by 250. Locked on A (`vault`) = that supply +
100 (the transfer to `nosuchacct`).

**Send it back.** Bob sends 1.00 of the wrapped token home to alice;
then carry the other way, as alice, with the number B's relay gives.

```
on_b push - <<JSON
[{"sender":"bob","service":"tokens","method":"transfer","data":{"token_id":2,"from":{"trustee":"bob","beneficiary":"bob","kind":0,"tag":""},"to":{"trustee":"bridge","beneficiary":"bob","kind":16,"tag":""},"amount":{"value":100},"memo":"to send home","data":"","flags":0,"terms":0}},
 {"sender":"bob","service":"bridge","method":"send","data":{"token":2,"amount":{"value":100},"toChain":"$ID_A","receiver":"alice","days":1}}]
JSON
ask relay.brgb.lvh.me:8833 "sent(toChain: \"$ID_A\")"
carry https://brgb.lvh.me:8833/ https://brga.lvh.me:8831/ --as alice --from-seq M --once
```

(M: what `sent` answered, less one.) The 1.00 is then in alice's deposit
on A; she takes it out as bob did, with token 3.

**The one left over.** Transfer 0 of token 2 (10.00, from the first run)
was never carried:

```
carry https://brga.lvh.me:8831/ https://brgb.lvh.me:8833/ --as bob --from-seq 0 --once
```

## 3. Receive through the terminal client (the real plugin)

This goes through the bridge's client plugin and the relay app's plugin
in the terminal client `clpsi`, as a page would: the relay app's plugin
fetches the proof from chain A and attaches it to the bridge's
transaction. It was run once on this pair as written below, with the
account `carol` on chain B and a transfer from `dave` on chain A (both
made for it; alice and bob were not touched): it printed
`applied in block 1100` and
`{"text":"Received: 3.00 wrapped #3 is in your balance.","taken":true}`.

The terminal client and the two plugins come from this tree's build
(`--dev`): the packages installed on the pair have the plugins as they
were before the last two merges.

```
CL=/Users/dlarimer/agents/app/bridge-build/clpsi-target/release/clpsi
SRC=/Users/dlarimer/agents/app/bridge/packages/user
export CLPSI_HOME=/tmp/bridge/try/clpsi-home CLPSI_PASSPHRASE=bridge-trial
C() { "$CL" -a https://brgb.lvh.me:8833 --cacert $HOME/.psibase-dev-ca-lvh/ca.pem --dev "bridge=$SRC/Bridge/client-plugin/dist" --dev "relay=$SRC/Relay/client-plugin/dist" "$@"; }
C whoami          # carol on https://brgb.lvh.me:8833 (already signed in; `C login carol` if not)
```

Send carol something from chain A first (as dave, whose token on A is
number 5), and get its number N and its body as section 2 shows
(`"sender":"dave"`, `"token_id":5`, `"token":5`, `"receiver":"carol"`).
A link carries the body as base64; from the hex `relayBody` answers:

```
BODY=$(printf '%s' <the hex> | xxd -r -p | base64 | tr '+/' '-_' | tr -d '=')
```

Then, as carol on chain B:

```
C call bridge provider '{"chain":"'$ID_A'"}'          # "brga.lvh.me:8831": entered already, and its two hosts allowed
C call bridge transfer '{"from_chain":"'$ID_A'","seq":N,"body":"'$BODY'"}'   # what the link says, and "state":"ready"
C call bridge receive  '{"from_chain":"'$ID_A'","seq":N,"body":"'$BODY'"}' --yes
C call bridge deposits '{}'
C call bridge send '{"token":"3","amount":"1.00","to_chain":"'$ID_A'","receiver":"dave","days":1}' --yes
C call bridge sent '{"page":{"first":20}}'
```

`receive` prints `bridge carries evidence: a proof of … bytes for
verify-rly, attached by relay`, then `applied in block …`, then the
plugin's sentence. A second `receive` of the same number answers "It was
received here already." `send` answers the link with the body in it.

For an account that has not done it yet, the provider is entered and its
hosts allowed like this (before that, `receive` answers
`no-provider: …`, and then `… is not on your list of outside hosts for
bridge through relay`):

```
C call bridge set_provider '{"chain":"'$ID_A'","root":"brga.lvh.me:8831"}'
C outside allow bridge relay.brga.lvh.me:8831 --via relay
C outside allow bridge merkle.brga.lvh.me:8831 --via relay
```

Not run: the bridge's full-screen view (`C open bridge`). It needs a
terminal a person sits at; its screens are tested against a played
plugin only.

## 4. Other things to ask the chains

```
ask bridge.brgb.lvh.me:8833 "wrappedTokens { homeChain homeToken token }"
ask bridge.brgb.lvh.me:8833 "judged(fromChain: \"$ID_A\", fromService: \"bridge\", body: \"<a body in hex>\") { would why kind amount receiver sender }"
ask relay.brgb.lvh.me:8833 "times { now voidWindow maxDays }"
ask bridge.brga.lvh.me:8831 "voided { channel toChain seq refunded }"
```

## A day later: take back what was not received

The 1.00 for `nosuchacct` can be received for one day from when it was
sent (the demo's run on 2026-12-08). After that:

```
cd /Users/dlarimer/agents/app/bridge
A=https://brga.lvh.me:8831 B=https://brgb.lvh.me:8833 \
DIR_A=/tmp/bridge/chains/a DIR_B=/tmp/bridge/chains/b \
BUILD=/Users/dlarimer/agents/app/bridge-build \
CARRY=/Users/dlarimer/agents/app/bridge-build/carrier-target/aarch64-apple-darwin/release/carry \
TAKE_BACK="3 2" packages/user/Bridge/live/demo.sh
```

It voids the transfer on B, carries the notice home and gives the 1.00
back into alice's deposit. **This part of the script has not been run**:
a void needs a day on a live clock. The same flow passes on tester
chains (`service/src/real_tests.rs`).

## Stopping the pair

```
kill $(cat /tmp/bridge/chains/a/psinode.pid) $(cat /tmp/bridge/chains/b/psinode.pid)
```

Nothing else belongs to the demo. To boot a new pair, into an empty
directory:

```
packages/user/Bridge/live/two-chains.sh /Users/dlarimer/agents/app/bridge-build <new directory>
```

and then run `demo.sh` once with `ENDORSE=1` before the line of section 1
(an endorsement is for good).

## What this demo does not show

- **The page.** It is not built: `MOCK.md` has its layout.
- **The terminal view.** Its screens are tested against a played plugin
  only. The client plugin has run for real through `clpsi call`
  (section 3): receive, send, the provider. Nothing has run in a browser.
- **A void, its notice and a take-back on a live clock**: a day is
  needed. Shown on tester chains.
- **A link.** The page's way to hand a transfer on is a link that
  carries its body; here the carrier reads the body from the sending
  chain's bridge instead.
- More than one producer on a chain; a third chain.
- The pair lives in `/tmp`: a restart of the machine removes it.
