#!/bin/bash
# Remote side of the walk's psibase client (runs on psiber.net, inside ~/claude-linux-drift only).
# Path mapping only: the --proxy socket becomes the walk node's own; the run's key files (made by the
# walk with `key generate -o`) live in walk6-keys here; the BOOT_KEY placeholder becomes the node's
# producer key file. No key is printed or leaves this machine.
set -euo pipefail
R=$HOME/claude-linux-drift/demo-rehearsal
CLI=$HOME/claude-linux-drift/build/rust/release/psibase
K=$R/walk6-keys; mkdir -p "$K"; chmod 700 "$K"
args=(); next=no
for a in "$@"; do
  if [ $next = yes ]; then args+=("unix:$R/db-k6/socket"); next=no; continue; fi
  [ "$a" = --proxy ] && next=yes
  case "$a" in
    */psibase-e2e-*.key|*/signup-via-invite-*.key) a="$K/$(basename "$a")";;
    */boot.key.placeholder) a="$R/db-k6-keys/prod.key";;
  esac
  args+=("$a")
done
cd "$R"
exec "$CLI" "${args[@]}"
