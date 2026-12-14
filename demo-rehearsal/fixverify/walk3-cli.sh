#!/bin/bash
# Remote side of the walk's psibase client (run on psiber.net, inside ~/claude-linux-drift only).
# Rewrites the --proxy socket to the walk node's own and signs with the node's producer key
# (never printed) when the command is `create` or an action's sender is prod.
set -euo pipefail
R=$HOME/claude-linux-drift/demo-rehearsal
CLI=$HOME/claude-linux-drift/build/rust/release/psibase
KEY=$R/db-gate-keys/prod.key
args=(); sign=no; next=no; has_sign=no
for a in "$@"; do
  if [ $next = yes ]; then args+=("unix:$R/db-gate/socket"); next=no; continue; fi
  [ "$a" = --proxy ] && next=yes
  [ "$a" = create ] && sign=yes
  [ "$a" = --sign ] && has_sign=yes
  args+=("$a")
done
in=$(cat)
case "$in" in *'"sender":"prod"'*) sign=yes;; esac
[ $has_sign = yes ] && sign=no
cd "$R"
if [ $sign = yes ]; then
  first=${args[0]}; rest=("${args[@]:1}")
  printf '%s' "$in" | "$CLI" "$first" --sign "$KEY" "${rest[@]}"
else
  printf '%s' "$in" | "$CLI" "${args[@]}"
fi
