#!/bin/sh
# relay-usage.sh <coturn log file> <node socket> <x-files host name, e.g. x-files.example.org>
#
# Tells the node what the relay carried, so that it is counted to the accounts that used it (XFILES.md, "The
# relay"; RELAY.md). Run it every few minutes, as the user that may read the log and open the node's socket.
#
# WHAT IT READS (coturn 4.19, `log-file=` with `simple-log`): the lines
#   <time> INFO usage: realm=<…>, username=<1797146262:alice.chat>, rp=…, rb=<bytes>, sp=…, sb=<bytes> (session <n>)
# coturn writes one for a session about every 2,048 packets AND when the session ends, each with what was carried
# SINCE THE ONE BEFORE (not a running total): so every such line is one entry, and their sum is the session.
# ("peer usage:" lines are the other side of the same packets and are not counted twice.)
#
# SAFE TO RUN AGAIN OVER THE SAME LINES: an entry's id is the line's own time and session, and the node counts an
# id once (and remembers it 40 days). `<log>.posted` keeps how many lines were done, only to save work.
# Start a new log file when the relay restarts (its session numbers begin again), and keep a log whole while
# sessions that began in it are still open.
set -eu
LOG=$1
SOCKET=$2
HOST=$3
STATE="$LOG.posted"
FROM=0
[ -f "$STATE" ] && FROM=$(cat "$STATE")
TOTAL=$(wc -l < "$LOG" | tr -d ' ')
# (A log shorter than what was done is a new log.)
[ "$TOTAL" -ge "$FROM" ] || FROM=0

post() {
  printf '{"entries":[%s]}' "$1" | curl -sS --fail --unix-socket "$SOCKET" -H "Host: $HOST" \
    -H 'Content-Type: application/json' --data-binary @- http://localhost/relay-usage
  echo
}

# The whole log is read (which sessions were let in is said where they began); only lines after FROM are posted.
head -n "$TOTAL" "$LOG" | awk -v from="$FROM" '
  # ONLY SESSIONS THE RELAY LET IN. coturn also writes a usage line, under the name the caller CLAIMED, for a
  # session it refused (a wrong or ended password): counting those would let anybody add to somebody else'"'"'s
  # bill by knocking with their name.
  $2 == "INFO" && $3 == "allocation" && $4 == "new," { if (match($0, /\(session [0-9]+\)/)) let_in[substr($0, RSTART + 9, RLENGTH - 10)] = 1 }
  NR > from && $2 == "INFO" && $3 == "usage:" {
    user = ""; rb = -1; sb = -1; session = ""
    if (match($0, /username=<[^>]*>/)) user = substr($0, RSTART + 10, RLENGTH - 11)
    if (match($0, / rb=[0-9]+/)) rb = substr($0, RSTART + 4, RLENGTH - 4) + 0
    if (match($0, / sb=[0-9]+/)) sb = substr($0, RSTART + 4, RLENGTH - 4) + 0
    if (match($0, /\(session [0-9]+\)/)) session = substr($0, RSTART + 9, RLENGTH - 10)
    # Only names of the node'"'"'s own making (digits, a colon, account.app), and only where something was carried.
    if (session != "" && (session in let_in) && rb >= 0 && sb >= 0 && rb + sb > 0 && user ~ /^[0-9]+:[a-z0-9-]+\.[a-z0-9-]+$/)
      printf "{\"id\":\"%s %s\",\"username\":\"%s\",\"bytes\":%d}\n", $1, session, user, rb + sb
  }' | {
  n=0
  batch=""
  # (The node takes at most 1,000 entries a post.)
  while IFS= read -r entry; do
    batch="${batch:+$batch,}$entry"
    n=$((n + 1))
    if [ "$n" -eq 1000 ]; then
      post "$batch"
      batch=""
      n=0
    fi
  done
  [ -z "$batch" ] || post "$batch"
}
echo "$TOTAL" > "$STATE"
