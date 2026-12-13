#!/bin/bash
# A chain to try clpsi on by hand: every app's client plugin and terminal
# view served from its own site on the chain (no --dev), two funded
# accounts, their keys in two clpsi vaults.
#
#   demo-chain.sh             boots it and leaves it running
#   demo-chain.sh stop        stops the node
#
#   NODE    psinode, rust/release/psibase, share/psibase/packages   [~/psibase-clpsi-node]
#   MODULES what rust/clpsi/dev-build.sh made                       [/tmp/clpsi-dev]
#   CLPSI   the clpsi binary                    [~/psibase-clpsi-target/rust/release/clpsi]
#   PORT    [8693]     CHAIN  [/tmp/clpsi-demo-chain]
#   HOMES   where the two vaults go: $HOMES-alice, $HOMES-bob       [~/.clpsi-demo]
#   PASSPHRASE of both vaults                                       [demo]
#
# It ends by printing the commands to try.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
NODE=${NODE:-$HOME/psibase-clpsi-node}
MODULES=${MODULES:-/tmp/clpsi-dev}
CLPSI=${CLPSI:-$HOME/psibase-clpsi-target/rust/release/clpsi}
PORT=${PORT:-8693}
CHAIN=${CHAIN:-/tmp/clpsi-demo-chain}
HOMES=${HOMES:-$HOME/.clpsi-demo}
PASSPHRASE=${PASSPHRASE:-demo}
PSIBASE="$NODE/rust/release/psibase"
API=(-a http://psibase.localhost/ --proxy "unix:$CHAIN/socket")

stop() {
    if [ -f "$CHAIN/psinode.pid" ]; then kill "$(cat "$CHAIN/psinode.pid")" 2>/dev/null || true; sleep 1; fi
}
if [ "${1:-}" = stop ]; then stop; exit 0; fi
for f in "$CLPSI" "$PSIBASE" "$MODULES/tokens/client/client-plugin.wasm" "$MODULES/tokens/cli/cli.wasm" \
         "$MODULES/symbol/client/client-plugin.wasm" "$MODULES/nft/client/client-plugin.wasm" "$MODULES/sites/client/client-plugin.wasm" \
         "$MODULES/profiles/client/client-plugin.wasm" "$(dirname "$CLPSI")/vault.wasm"; do
    [ -e "$f" ] || { echo "missing: $f (rust/clpsi/dev-build.sh makes the modules and clpsi)" >&2; exit 1; }
done

stop
mkdir -p /tmp/trash
# Never deleted: moved where it can be looked at.
[ -e "$CHAIN" ] && mv "$CHAIN" "/tmp/trash/$(basename "$CHAIN")-$(date +%s)"
for who in alice bob; do
    [ -e "$HOMES-$who" ] && mv "$HOMES-$who" "/tmp/trash/$(basename "$HOMES")-$who-$(date +%s)"
done

echo "booting a chain in $CHAIN on port $PORT"
bash "$ROOT/tools/page-load/boot-chain.sh" "$NODE" "$PORT" "$CHAIN" > /dev/null
push() { "$PSIBASE" push - "${API[@]}" > /dev/null; }
"$PSIBASE" install --package-source "$NODE/share/psibase/packages" --local -y XIndex XEvents "${API[@]}" > /dev/null
"$PSIBASE" install --package-source "$NODE/share/psibase/packages" -y Tokens "${API[@]}" > /dev/null

# Each app's modules onto its own site. Billing is on: an app's account
# needs fuel to store its files (what the billing service, `vserver`,
# holds for it under its own kind 31).
for app in tokens profiles symbol nft sites; do
    echo "[{\"sender\":\"prod\",\"service\":\"tokens\",\"method\":\"transfer\",\"data\":{\"token_id\":1,\"from\":{\"trustee\":\"prod\",\"beneficiary\":\"prod\",\"kind\":0,\"tag\":\"\"},\"to\":{\"trustee\":\"vserver\",\"beneficiary\":\"$app\",\"kind\":31,\"tag\":\"\"},\"amount\":{\"value\":100000000},\"memo\":\"fuel\",\"data\":\"\",\"flags\":0,\"terms\":0}}]" | push
    for file in client/client-plugin.wasm cli/cli.wasm; do
        [ -e "$MODULES/$app/$file" ] || continue
        "$PSIBASE" upload -S "$app" -t application/wasm "$MODULES/$app/$file" "/$file" "${API[@]}" > /dev/null
        echo "  $app/$file  $(shasum -a 256 "$MODULES/$app/$file" | cut -c1-16)…  on $app's site"
    done
done

# Two accounts, each with its key in a vault of its own, funded as a
# sign-up is: fuel, and 100 PSI that WAIT, held by genesis. Nothing is
# accepted for an account (gofractally/psibase#2404): each accepts PSI and
# claims the payment in its own wallet, as the lines printed at the end say.
for who in alice bob; do
    export CLPSI_HOME="$HOMES-$who" CLPSI_PASSPHRASE="$PASSPHRASE"
    "$CLPSI" "${API[@]}" key generate "$who" > "$CHAIN/$who.pub"
    "$PSIBASE" create -k "$CHAIN/$who.pub" "$who" "${API[@]}" > /dev/null
    # (Fuel from the treasury, and 100 PSI a producer releases from what
    # genesis holds: they wait for the account, as a payment to an account
    # that has not accepted PSI does.)
    echo "[{\"sender\":\"prod\",\"service\":\"tokens\",\"method\":\"transfer\",\"data\":{\"token_id\":1,\"from\":{\"trustee\":\"prod\",\"beneficiary\":\"prod\",\"kind\":0,\"tag\":\"\"},\"to\":{\"trustee\":\"vserver\",\"beneficiary\":\"$who\",\"kind\":31,\"tag\":\"\"},\"amount\":{\"value\":1000000},\"memo\":\"fuel\",\"data\":\"\",\"flags\":0,\"terms\":0}},{\"sender\":\"prod\",\"service\":\"genesis\",\"method\":\"release\",\"data\":{\"to\":\"$who\",\"amount\":{\"value\":1000000}}}]" | push
    "$CLPSI" "${API[@]}" login "$who" > /dev/null
    echo "  $who: fuel, and 100 PSI waiting from genesis; key in the vault $CLPSI_HOME (passphrase: $PASSPHRASE)"
done
unset CLPSI_HOME CLPSI_PASSPHRASE

cat <<TRY

The chain runs (pid $(cat "$CHAIN/psinode.pid")). Two terminals:

  CLPSI_HOME=$HOMES-alice $CLPSI          # alice: the home screen; 1 opens the wallet
  CLPSI_HOME=$HOMES-bob   $CLPSI tokens  # bob: straight into the wallet

FIRST, in each wallet:  2  is Waiting: "genesis sent you 100.0000 PSI". Neither account has
accepted PSI, so its own balance is 0 and it can send nothing yet.  a  on that line agrees to
PSI's terms and claims it (one transaction, paid from the fuel the account was given).

In alice's wallet:  s  sends (bob 5, Enter on the last field; the vault's passphrase
is asked once: $PASSPHRASE).  In bob's:  2  is Waiting,  a  accepts.
  5  Issuer:  n  a new token;  m  mint;  y  buy a symbol (the price is shown first;
     clpsi then asks, with the transaction's arguments decoded: it crosses apps)
  6  Permissions    F1  back to the home screen (its numbers open Profiles, the symbol market)
One app asking another for your data (the wallet asks Profiles for a display name):
  as alice, on the home screen open profiles,  e  and give a display name
  as alice, in the wallet,  s  bob 1 ... with a transfer that waits:  :send is plain; use the
     command line of a script:  CLPSI_HOME=$HOMES-alice CLPSI_PASSPHRASE=$PASSPHRASE $CLPSI call tokens send \\
       '{"token":1,"to":"bob","amount":"1","memo":"hello","require_ack":true}'
  as bob, in the wallet,  2  (Waiting): clpsi brings PROFILES' own view to the front, its title
     bar in its own colour naming tokens;  a  allows,  d  declines,  F1  leaves it undecided.
     Allowed: back in the wallet, "alice (Alice ...)". Open profiles as bob:  x  takes it back.
  :  a command line (:send bob 1 psi tea   :price cat   :icon cat ~/some.png)
From a script, as alice:
  CLPSI_HOME=$HOMES-alice $CLPSI apps
  CLPSI_HOME=$HOMES-alice CLPSI_PASSPHRASE=$PASSPHRASE $CLPSI call tokens balances '{"page":{"first":10}}'
  CLPSI_HOME=$HOMES-alice $CLPSI describe tokens --typescript
Stop it:  $0 stop   (with the same CHAIN)
TRY
