# What the walk does on the chain and to "Ethereum" from the command line:
# sourced by walk.sh (the set-up) and by side.sh (one step at a time, asked
# for by browser.mjs while the page is watched). The environment is
# check-app's (tools/check-app's header).
#
# THE ETHEREUM SIDE IS A TEST. No proof is taken from an Ethereum node: the
# vault, the two coins registered with it, the three deposits and the three
# executed batches are transactions of the bridge's test chain
# (offchain/fixtures runs the checked-in vault in an EVM), saved with their
# proofs in ../eth-relay/core/fixtures/relay-fixture.json
# (the vault's three signers are the keys of the seeds 01.., 02.., 03..,
# which is why the providers' daemons are given those seeds here). The
# beacon chain is the relay's TEST one (one known key, 512 times) at this
# run's clock. Every proof and signature is really checked on the chain.
# (One part is not the evidence's: the deposits the person brings over
# herself, which her client plugin proves from the development node below.)
: "${BUILD:?}" "${CHAIN:?}" "${PSIBASE_HOST:?}" "${PORT:?}" "${PSIBASE_CA:?}" "${APP_DIR:?}" "${LOGS:?}" "${REPO:?}"
PSIBASE=$BUILD/rust/release/psibase
RELAY_DIR=$REPO/apps/eth-relay
SIGNING_DIR=$REPO/apps/signing
FIXTURE=$RELAY_DIR/core/fixtures/relay-fixture.json
W=$(dirname "$LOGS")/walk-ethereum
DAEMON=$SIGNING_DIR/offchain/daemon/target/release/signing-daemon
RELAYER=$RELAY_DIR/offchain/relayer/target/release/eth-relayer
BEACON=$RELAY_DIR/target/release/examples/dev_beacon
export ETH_RELAYER_SCHEMAS="ethrelay=$RELAY_DIR/eth-relay.app/server/service.schema.json,eth=$APP_DIR/ethereum.app/server/service.schema.json"
# (The relayer speaks https only, and trusts the authority PSIBASE_CA names.)
NODE_URL="https://$PSIBASE_HOST:$PORT/"
P() { "$PSIBASE" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$CHAIN/socket"; }
push() { echo "$1" | P push --trace error -; }
fuel() { bash "$REPO/tools/apps-demo/fuel.sh" "$BUILD" "$CHAIN" "$1"; }
# The answer of one action, out of the trace of the transaction that ran it.
answer() { # <sender> <service> <method> <data json>
    echo "[{\"sender\":\"$1\",\"service\":\"$2\",\"method\":\"$3\",\"data\":$4}]" | P push --trace json - 2>> "$LOGS/walk-steps.log" | python3 -c '
import json, sys
method = sys.argv[1]
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == method and x.get("retval") is not None:
            print(json.dumps(x["retval"])); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin)); sys.exit(1)' "$3"
}
field() { python3 -c 'import json,sys; v=json.load(sys.stdin)
for k in sys.argv[1].split("."): v = v[int(k)] if isinstance(v, list) else v[k]
print(v)' "$1"; }
fixture() { python3 -c 'import json,sys; v=json.load(open(sys.argv[1]))
for k in sys.argv[2].split("."): v = v[int(k)] if isinstance(v, list) else v[k]
print(v if isinstance(v, str) else json.dumps(v))' "$FIXTURE" "$1"; }

# A COIN IN THE BRIDGE, by its contract (ETH's is all zeros): its token and
# its counts, as the bridge holds them (coinOf). The bridge takes any ERC20
# coin the vault registered: this walk registers the evidence's two (a
# standard coin of 18 decimals, and one that behaves as Tether does, of 6).
ETH_CONTRACT=0000000000000000000000000000000000000000
coin_at() { answer eth eth coinOf "{\"contract\":\"$1\"}"; }
eth_coin() { coin_at "$ETH_CONTRACT"; }
# The contract of the evidence's coin `coin` (the standard one) or `tether`.
contract_of() { case "$1" in coin) fixture evm.coins.0.contract ;; tether) fixture evm.coins.1.contract ;; *) return 1 ;; esac; }

# THE PROVIDERS: one pass of each daemon (its config is walk.sh's).
daemons() { local i; for i in 1 2 3; do "$DAEMON" once "$W/daemon-$i.json" || true; done; }
until_true() { # <tries> <test command...>: one pass of each daemon, then the test
    local tries=$1; shift
    for _ in $(seq 1 "$tries"); do
        daemons
        if "$@"; then return 0; fi
        sleep 2
    done
    return 1
}

# THE RELAY. The test beacon chain (its start is written by walk.sh: slot 9000 is then).
# beacon <evm block name> <bootstrap: true|false> <out>: the test committee's proof that the block is final now.
beacon() {
    python3 - "$W" "$FIXTURE" "$1" "$2" <<'PY' | "$BEACON" > "$3"
import json, sys, time
w, fixture, block, bootstrap = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4] == "true"
network = json.load(open(w + "/network.json")); evm = json.load(open(fixture))["evm"]
slot = (int(time.time()) - network["genesis_time"]) // 12 - 3
print(json.dumps({"network": network, "block": evm[block]["block"], "slot": slot, "bootstrap": bootstrap}))
PY
}
# bundle <out> <actions json> <witness file or fixture proof name>...: what the relayer submits.
bundle() {
    python3 - "$FIXTURE" "$@" <<'PY'
import json, os, sys
fixture, out, actions = json.load(open(sys.argv[1])), sys.argv[2], json.loads(sys.argv[3])
witnesses = [json.load(open(w))["witness"] if os.path.exists(w) else fixture["proofs"][w]["witness"] for w in sys.argv[4:]]
json.dump({"actions": actions, "witnesses": witnesses}, open(out, "w"))
PY
}
submit() { "$RELAYER" submit "$NODE_URL" "$1" "$W/relayer1.pem"; }
fact_of() { python3 -c 'import json,sys; print(json.dumps(json.dumps(json.load(open(sys.argv[1]))["fact"])))' "$1"; }       # a made proof's fact, as a JSON string
fact_in() { python3 -c 'import json,sys; print(json.dumps(json.dumps(json.load(open(sys.argv[1]))["proofs"][sys.argv[2]]["fact"])))' "$FIXTURE" "$1"; }  # a fixture proof's
# relay_update <evm block name>: a beacon slot later, the test committee signs that block as final.
relay_update() {
    sleep 13
    beacon "$1" false "$W/update-$1.json" &&
        bundle "$W/b-update-$1.json" "[{\"sender\":\"publisher\",\"service\":\"ethrelay\",\"method\":\"update\",\"data\":{\"fact_json\":$(fact_of "$W/update-$1.json")}}]" "$W/update-$1.json" &&
        submit "$W/b-update-$1.json"
}

# THE WALLET'S ETHEREUM: the development node (offchain/devnode, A TEST
# TOOL: an Ethereum in memory, chain 1337, never for anything of value) IN
# ITS EVIDENCE MODE: its chain is the test evidence's own, as the generator
# runs it, so the vault and the two coins the bridge is bound to are on it,
# with the three batches executed, and the wallet's read can ask that vault
# what it keeps for an address. Its funded account is the generator's own
# deployer (a TEST key its library makes: nothing of it is here).
# walk.sh builds it; browser.mjs starts it and leaves the line it said in
# devnode.json (its port among it); side.sh's give-eth and give-coins are
# its faucet. It is started with `--beacon <network.json>` (the relay's own
# network, as walk.sh wrote it): it then answers a light client's routes
# too, as a TEST beacon chain of the same one known key, in which its own
# blocks become final 24 to 36 seconds after their date. THE ONLY PROOFS
# THE BRIDGE CHECKS FROM THIS NODE are of the deposits the person brings
# over herself (browser.mjs, "her own deposits"): every other proof of the
# walk is the evidence file's.
DEVNODE=$APP_DIR/offchain/fixtures/target/release/eth-devnode
devnode_port() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["port"])' "$W/devnode.json"; }

# WHAT A CLIENT READS OF IT: the deployed query service (eth+1), asked at
# the bridge's own host what the bridge's client plugin asks, in the
# plugin's own words (client-plugin/src/queries.rs): what is everybody's,
# and batch 0. browser.mjs asks, from the walk's browser, and leaves the
# answers in read-<name>-{public,batch}.json; `held` holds them to what the
# walk did. (What is one account's own is answered to that account alone:
# it is asked once, at the walk's end, and held by `side.sh own`;
# browser.mjs's header says why. That the bridge SAYS each change as it
# happens is what the page shows with nothing pressed, in the same walk.)
QUERIES=$APP_DIR/client-plugin/src/queries.rs
PUBLIC_QUERY=$(sed -n 's/^pub const PUBLIC_QUERY: &str = "\(.*\)";$/\1/p' "$QUERIES")
MINE_FIELDS=$(sed -n 's/^pub const MINE_FIELDS: &str = "\(.*\)";$/\1/p' "$QUERIES")
BATCH_FIELDS=$(sed -n 's/^pub const BATCH_FIELDS: &str = "\(.*\)";$/\1/p' "$QUERIES")
# held <name> <more arguments> : the two answers read-<name>-*.json, checked
# by the Python on standard input (public, batch: the answers; f: the
# fixture; args: the arguments).
held() {
    local name=$1; shift
    { cat <<'PY'
import json, sys
w, name, f, args = sys.argv[1], sys.argv[2], json.load(open(sys.argv[3])), sys.argv[4:]
public, batch = (json.load(open(f"{w}/read-{name}-{n}.json")) for n in ("public", "batch"))
print(json.dumps([public, batch]))
for read in (public, batch):
    assert not read.get("errors"), read
# Bytes of an answer (an address, a hash, a signature, a call), as their hex
# digits: JSON has none, and a door writes a list of numbers or the digits.
def hx(v):
    return v.lower() if isinstance(v, str) else bytes(v).hex()
bridge, coins, batches, detail = public["data"]["bridge"], public["data"]["coins"], public["data"]["batches"], batch["data"]["batch"]
# ETH among the coins: the one whose contract is all zeros. (None before the bridge is set up.)
eth = next((c for c in coins if set(hx(c["contract"])) == {"0"}), None)
# The evidence's two coins among them, once the vault's registration of each is proven.
coin, tether = (next((c for c in coins if hx(c["contract"]) == e["contract"]), None) for e in f["evm"]["coins"])
PY
      cat; } | python3 - "$W" "$name" "$FIXTURE" "$@"
}
