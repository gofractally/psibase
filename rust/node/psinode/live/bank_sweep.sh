#!/bin/sh
# bank_sweep.sh <work dir> <label> <connections of each client> <seconds> <rate>...
# One load (bank_bench.py load, 5 clients, 10 s of warm-up) for each offered
# rate, all clients together, transfers a second; 0 is a closed loop. Each
# result is one line of <work dir>/<label>.jsonl; bank_show.py prints them
# as a table. The environment of bank.sh applies.
set -e
here=$(cd "$(dirname "$0")" && pwd)
[ $# -ge 5 ] || { echo "usage: bank_sweep.sh <work dir> <label> <connections> <seconds> <rate>..." >&2; exit 2; }
work=$1; label=$2; connections=$3; seconds=$4; shift 4
for rate in "$@"; do
    "$here/bank.sh" "$work" load --clients "${BANK_CLIENTS:-5}" --connections "$connections" --rate "$rate" \
        --seconds "$seconds" --warmup 10 --label "$label-r$rate" | tail -1 >> "$work/$label.jsonl"
    sleep 5
done
