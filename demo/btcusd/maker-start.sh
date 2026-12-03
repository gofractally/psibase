#!/bin/bash
# Starts the market maker and the small random taker (each only if it is not running).
#   maker-start.sh            both          maker-start.sh maker | taker     one of them
. "$(dirname "$0")/env.sh"
running $CHAIN/psinode.pid || { echo "the node is not running: start.sh" >&2; exit 1; }
for bot in ${1:-maker taker}; do
    if running $D/maker/$bot.pid; then echo "$bot: already running (pid $(cat $D/maker/$bot.pid))"; continue; fi
    cfg=$D/maker/config.json; [ $bot = taker ] && cfg=$D/maker/taker.json
    python3 $D/scripts/detach.py $D/maker/$bot.pid $D/logs/$bot.log $D/maker /usr/bin/python3 -u $D/maker/$bot.py $cfg
    sleep 1; running $D/maker/$bot.pid && echo "$bot: started (pid $(cat $D/maker/$bot.pid)), log $D/logs/$bot.log" || echo "$bot: did NOT start; see $D/logs/$bot.log" >&2
done
