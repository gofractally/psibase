#!/bin/bash
# A local node for walking through sign-up and the file store by hand.
#
#   node.sh start    start the stand-in sign-in provider and the node;
#                    boot and configure the chain the first time
#   node.sh stop     stop both
#   node.sh status   say what is running
#
# Sign-up uses a provider named "github" whose three URLs point at
# oauth-stub.py on this machine, so the flow is the real one but nothing
# leaves the machine and no identity is checked.
#
# Environment:
#   PSIBASE_BUILD   build directory            (default ~/psibase-verify-lean-build)
#   PSIBASE_LOCAL   where the chain lives      (default ~/psibase-local)
#   PSIBASE_CA      dev certificate directory  (default ~/.psibase-dev-ca)
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
BUILD="${PSIBASE_BUILD:-$HOME/psibase-verify-lean-build}"
DIR="${PSIBASE_LOCAL:-$HOME/psibase-local}"
CA="${PSIBASE_CA:-$HOME/.psibase-dev-ca}"
HOST=psibase.localhost
PORT=8443
STUB_PORT=9911
# The account that creates and pays for new accounts
SPONSOR=sponsor
# The account this node runs jobs as
PROVIDER=ipfsnode
SOCK="$DIR/socket"
CLI=("$BUILD/rust/release/psibase")
API=(-a "http://$HOST/" --proxy "unix:$SOCK")
PKGS=(--package-source "$BUILD/share/psibase/packages")

url() { echo "https://$1.$HOST:$PORT"; }
# curl to a subdomain of the node; *.localhost is resolved by hand so this
# works whatever the system resolver thinks
ncurl() {
   local sub="$1"; shift
   curl -sS --cacert "$CA/ca.pem" --resolve "$sub.$HOST:$PORT:127.0.0.1" "$@"
}
running() { [ -f "$1" ] && kill -0 "$(cat "$1")" 2>/dev/null; }

stop() {
   for name in node stub; do
      if running "$DIR/$name.pid"; then
         kill "$(cat "$DIR/$name.pid")"
         echo "stopped $name"
      fi
      rm -f "$DIR/$name.pid"
   done
}

status() {
   for name in node stub; do
      if running "$DIR/$name.pid"; then echo "$name: running (pid $(cat "$DIR/$name.pid"))"
      else echo "$name: not running"; fi
   done
}

start() {
   mkdir -p "$DIR"
   if ! running "$DIR/stub.pid"; then
      nohup python3 "$HERE/oauth-stub.py" "$STUB_PORT" >>"$DIR/stub.log" 2>&1 &
      echo $! >"$DIR/stub.pid"
   fi
   if ! running "$DIR/node.pid"; then
      rm -f "$SOCK"
      nohup "$BUILD/psinode" "$DIR/chain" --producer prod --host "$HOST" \
         --listen "https://127.0.0.1:$PORT" --listen "$SOCK" \
         --tls-cert "$CA/$HOST.pem" --tls-key "$CA/$HOST.key" >>"$DIR/node.log" 2>&1 &
      echo $! >"$DIR/node.pid"
      for _ in $(seq 60); do [ -S "$SOCK" ] && break; sleep 0.5; done
      sleep 2
   fi

   local installed
   installed="$("${CLI[@]}" list "${API[@]}" --installed 2>/dev/null || true)"
   if [[ "$installed" != *DevDefault* ]]; then
      echo "booting the chain (about a minute)..."
      "${CLI[@]}" boot "${API[@]}" -p prod "${PKGS[@]}" DevDefault >"$DIR/boot.log" 2>&1
      sleep 4  # the first blocks have to be applied before anything refers to them
   fi
   # Node-local services, installed once: reinstalling x-keys would
   # replace the node's keys. Right after boot the first blocks may not
   # have been applied yet, so try a few times.
   local have
   have="$("${CLI[@]}" list "${API[@]}" --local --installed 2>/dev/null || true)"
   for pkg in XKeys XSignup XIpfs; do
      [[ "$have" == *"$pkg "* ]] && continue
      for attempt in 1 2 3 4 5; do
         if "${CLI[@]}" install "${API[@]}" "${PKGS[@]}" --local -y "$pkg" >"$DIR/install-$pkg.log" 2>&1; then
            echo "installed $pkg"; break
         fi
         [ "$attempt" = 5 ] && { tail -2 "$DIR/install-$pkg.log"; exit 1; }
         sleep 2
      done
   done

   # The sign-up service: open, sponsored by $SPONSOR, one provider called
   # "github" that is really the stub.
   local stub="http://127.0.0.1:$STUB_PORT"
   ncurl x-signup -X PUT "$(url x-signup)/config" -H "Content-Type: application/json" -d '{
      "open": true, "sponsor": "'"$SPONSOR"'", "dev_provider": false,
      "providers": [{
         "name": "github", "label": "GitHub (local stand-in)",
         "client_id": "local-stub", "client_secret": "local-stub-secret",
         "authorize_url": "'"$stub"'/authorize",
         "token_url": "'"$stub"'/token",
         "user_url": "'"$stub"'/user",
         "scope": "read:user", "id_field": "id", "handle_field": "login",
         "token_auth": "post"}]}' -o /dev/null -w "sign-up config: %{http_code}\n"

   # The sponsor account pays for and creates new accounts; its key is the
   # node's own.
   # As on a public node: an app's page needs a signed-in account.
   ncurl x-http -X PUT "$(url x-http)/identity_gate" -H "Content-Type: application/json" \
      -d '{"required":true}' -o /dev/null -w "sign-in required for apps: %{http_code}\n"

   local sponsor
   sponsor="$(ncurl x-signup "$(url x-signup)/sponsor")"
   if [[ "$sponsor" != *'"ready":true'* ]]; then
      python3 -c "import json,sys; sys.stdout.write(json.loads(sys.argv[1])['key'])" "$sponsor" >"$DIR/sponsor.pem"
      "${CLI[@]}" create "${API[@]}" -k "$DIR/sponsor.pem" "$SPONSOR" >"$DIR/sponsor.log" 2>&1 || true
      sleep 2
      sponsor="$(ncurl x-signup "$(url x-signup)/sponsor")"
   fi
   if [[ "$sponsor" == *'"ready":true'* ]]; then echo "sponsor account: ready"
   else echo "sponsor account: NOT ready (see $DIR/sponsor.log)"; fi

   # This node as a provider of jobs (gofractally/psibase#2320): it runs as
   # the chain account $PROVIDER, with a key of its own, and says on chain
   # that it is reached at the file store's address.
   local provider
   provider="$(ncurl x-ipfs -X PUT "$(url x-ipfs)/provider" -H "Content-Type: application/json" \
      -d '{"account":"'"$PROVIDER"'"}')"
   if [ ! -f "$DIR/provider.done" ]; then
      python3 -c "import json,sys; sys.stdout.write(json.loads(sys.argv[1])['key'])" "$provider" >"$DIR/provider.pem"
      "${CLI[@]}" create "${API[@]}" -k "$DIR/provider.pem" "$PROVIDER" >"$DIR/provider.log" 2>&1 || true
      sleep 2
      ncurl x-ipfs -X POST "$(url x-ipfs)/provider/domain" -H "Content-Type: application/json" \
         -d '{"domain":"x-ipfs.'"$HOST:$PORT"'"}' -o /dev/null -w "provider $PROVIDER registered: %{http_code}\n" &&
         touch "$DIR/provider.done"
   fi

   # Compilers for jobs: clang, wasm-ld and rustc built for WebAssembly, with
   # their libraries, offered as the provider's tools. toolbox.py says where
   # it looks for them; what it does not find is left out.
   if [ ! -f "$DIR/tools.done" ]; then
      sleep 3  # the provider's registration has to be in a block first
      local tools
      tools="$(python3 "$HERE/toolbox.py" "$DIR/chain/state/files" | tail -1)"
      if [ -n "$tools" ]; then
         ncurl x-ipfs -X POST "$(url x-ipfs)/provider/tools" -H "Content-Type: application/json" \
            -d '{"root":"'"${tools%% *}"'","size":'"${tools##* }"'}' -o /dev/null \
            -w "tools offered (${tools%% *}): %{http_code}\n" && touch "$DIR/tools.done"
      fi
   fi

   cat <<EOF

Node is up.
  Home page     https://$HOST:$PORT/
  Files and jobs $(url ipfs)/
  File store    $(url x-ipfs)/
  Node admin    $(url x-admin)/
  Logs          $DIR/node.log, $DIR/stub.log
  Files on disk $DIR/chain/state/files/x-ipfs/

Upload a file:
  python3 $(cd "$HERE/../../packages/local/XIpfs/tools" && pwd)/upload.py $(url x-ipfs) <file> $CA/ca.pem
then open $(url x-ipfs)/ipfs/<the content id it prints>
EOF
}

case "${1:-}" in
   start) start ;;
   stop) stop ;;
   status) status ;;
   *) echo "usage: $0 start|stop|status" >&2; exit 2 ;;
esac
