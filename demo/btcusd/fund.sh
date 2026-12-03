#!/bin/bash
# Sends an account test BTC and test USD from the demo's issuer (and tops its fuel up).
#   fund.sh <account> [BTC, default 2] [USD, default 200000]
# The account must exist (make it in the browser first: README.txt, step 2).
. "$(dirname "$0")/env.sh"
WHO=${1:?usage: fund.sh <account> [BTC] [USD]}
S=$D/chain-state.json
[ -f $S ] || { echo "the demo is not seeded ($S is missing)" >&2; exit 1; }
running $CHAIN/psinode.pid || { echo "the node is not running: $D/start.sh" >&2; exit 1; }
read -r BTC USD PSI MARKET BP UP <<<"$(python3 -c "import json;s=json.load(open('$S'));print(s['btc'],s['usd'],s['psi'],s['market'],s['btc_precision'],s['usd_precision'])")"
units() { python3 -c "from decimal import Decimal as D;import sys;print(int(D(sys.argv[1])*10**int(sys.argv[2])))" "$1" "$2"; }
B=$(units "${2:-2}" $BP); U=$(units "${3:-200000}" $UP)
t() { echo "{\"sender\":\"$1\",\"service\":\"tokens2\",\"method\":\"transfer\",\"data\":{\"token_id\":$2,\"from\":{\"trustee\":\"$1\",\"beneficiary\":\"$1\",\"kind\":0,\"tag\":\"\"},\"to\":$3,\"amount\":{\"value\":$4},\"memo\":\"$5\",\"data\":\"\",\"requireAck\":false}}"; }
mine="{\"trustee\":\"$WHO\",\"beneficiary\":\"$WHO\",\"kind\":0,\"tag\":\"\"}"
echo "[$(t issuer $BTC "$mine" $B "test BTC from the demo"),$(t issuer $USD "$mine" $U "test USD from the demo")]" \
    | P push -s $D/keys/issuer.key --console=false - > /dev/null 2> $D/logs/fund-last-error.txt || {
    if grep -q "account does not exist" $D/logs/fund-last-error.txt; then echo "there is no account \"$WHO\" on the demo chain yet: sign up in the browser first (https://exchange.$HOST:$PORT/)" >&2
    else echo "the transfer was refused:" >&2; tail -n 3 $D/logs/fund-last-error.txt >&2; fi; exit 1; }
# Fuel (what a transaction costs): 500 PSI more, from the chain's treasury, so that it does not run dry while playing.
fuel="{\"trustee\":\"vserver\",\"beneficiary\":\"$WHO\",\"kind\":2,\"tag\":\"\"}"
echo "[$(t prod $PSI "$fuel" 5000000 "fuel from the demo")]" \
    | P push --console=false - > /dev/null || echo "(the fuel top-up was refused: not needed to go on)" >&2
cat <<TXT
Sent to $WHO: ${2:-2} BTC (token #$BTC) and ${3:-200000} USD (token #$USD), and fuel.

They WAIT in the wallet until $WHO accepts them. What to do now, in the browser:

 1. Open the exchange:  https://exchange.$HOST:$PORT/?market=$MARKET
 2. Press "Deposit" (in the order ticket's tabs), choose BTC, type an amount (e.g. 1), press the link to the wallet.
 3. The wallet's deposit page says the BTC sent to you is waiting, with a link to the token's screen:
    follow it, press "Agree and accept" (or "Accept"), then go BACK in the browser.
 4. Press the wallet's button "Deposit ... with exchange", then "Back to exchange".
 5. The same for USD (Deposit, choose USD, e.g. 100000).
    (Accepting directly: https://tokens2.$HOST:$PORT/token/$BTC  and  https://tokens2.$HOST:$PORT/token/$USD )
You then have a trading balance: buy and sell on the page, or in the terminal (README.txt).
TXT
