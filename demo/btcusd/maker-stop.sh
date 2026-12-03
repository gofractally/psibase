#!/bin/bash
# Stops the market maker (it cancels its resting orders first) and the taker.
#   maker-stop.sh             both          maker-stop.sh maker | taker      one of them
. "$(dirname "$0")/env.sh"
for bot in ${1:-taker maker}; do
    if running $D/maker/$bot.pid; then
        pid=$(cat $D/maker/$bot.pid); kill $pid
        for _ in $(seq 1 30); do kill -0 $pid 2>/dev/null || break; sleep 0.5; done
        kill -0 $pid 2>/dev/null && echo "$bot: pid $pid is still stopping" || echo "$bot: stopped"
    else echo "$bot: not running"; fi
done
