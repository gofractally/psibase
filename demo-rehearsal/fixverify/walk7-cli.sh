#!/bin/bash
# Remote side of the walk7 psibase client (runs on psiber.net, inside ~/claude-linux-drift only).
# Path mapping only: the --proxy socket becomes the walk node's own; the run's key files (made by the
# walk with `key generate -o`) live in walk7-keys here; the BOOT_KEY / BOOT_BLOCK_KEY placeholders
# become the node's producer-account key and block key files. No key is printed or leaves this machine.
set -euo pipefail
R=$HOME/claude-linux-drift/demo-rehearsal
CLI=$HOME/claude-linux-drift/build/rust/release/psibase
K=$R/walk7-keys; mkdir -p "$K"; chmod 700 "$K"
export SSL_CERT_FILE=$R/tls-walk2/ca.pem
args=(); next=no
for a in "$@"; do
  if [ $next = yes ]; then args+=("unix:$R/db-k7/socket"); next=no; continue; fi
  [ "$a" = --proxy ] && next=yes
  case "$a" in
    */psibase-e2e-*.key|*/signup-via-invite-*.key) a="$K/$(basename "$a")";;
    */boot.key.placeholder) a="$R/db-k7-keys/prod.key";;
    */block.key.placeholder) a="$R/db-k7-keys/block.key";;
  esac
  args+=("$a")
done
cd "$R"
exec "$CLI" "${args[@]}"
