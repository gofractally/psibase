#!/bin/bash
# ONCE: boots the demo's chain (billing on, sign-up's development provider, the identity gate on) as the browser tests
# boot theirs (tools/tokens2-demo/demo-chain.sh of the demo branch, port and directory named), then installs the
# Exchange and the rest FROM PACKAGES. Refuses if a chain is there already (demo-chain.sh would wipe it).
. "$(dirname "$0")/../env.sh"
[ -e $CHAIN ] && { echo "$CHAIN exists: move it away first (mv $CHAIN /tmp/trash/...) if a NEW chain is really wanted" >&2; exit 1; }
[ -z "$(lsof -ti tcp:$PORT 2>/dev/null)" ] || { echo "port $PORT is in use" >&2; exit 1; }
# STUB: an address nothing listens on, so that sign-up keeps the development provider whatever else runs on this machine.
BUILD=$RT STUB=http://127.0.0.1:1 bash $HOME/psibase-exchange-demo/tools/tokens2-demo/demo-chain.sh $PORT $CHAIN
cd $RT
P install --package-source share/psibase/packages -y Exchange Profiles Symbol Nft Supervisor CommonApi 2>&1 | tail -3
P list --installed 2>&1 | tr '\n' ' '
