# The Exchange demo's places: every script here reads this.
D=$HOME/exchange-demo
PORT=8767
CHAIN=$D/chain
RT=$D/runtime                 # psinode, rust/release/psibase, share/psibase/packages
HOST=psibase.localhost
SOCK=$CHAIN/socket
PSIBASE=$RT/rust/release/psibase
P() { "$PSIBASE" "$@" -a http://$HOST/ --proxy "unix:$SOCK"; }
running() { [ -f "$1" ] && kill -0 "$(cat "$1")" 2>/dev/null; }
