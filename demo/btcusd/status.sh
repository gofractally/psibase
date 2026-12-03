#!/bin/bash
# What is running, and the last lines of the maker's log.
. "$(dirname "$0")/env.sh"
running $CHAIN/psinode.pid && echo "node:  running (pid $(cat $CHAIN/psinode.pid)) https://$HOST:$PORT" || echo "node:  NOT running   ($D/start.sh)"
for bot in maker taker; do running $D/maker/$bot.pid && echo "$bot: running (pid $(cat $D/maker/$bot.pid))" || echo "$bot: NOT running   ($D/maker-start.sh)"; done
echo "--- $D/logs/maker.log"; tail -n 5 $D/logs/maker.log 2>/dev/null
echo "--- $D/logs/taker.log"; tail -n 3 $D/logs/taker.log 2>/dev/null
