#!/bin/sh
# Run against a chain with matching @pside locks. Pass global connection
# options (e.g. --proxy unix:/... --local) after the new scratch directory.
# The CLI receives an empty executable search path throughout.
set -eu
bin=$1
origin=$2
mkdir -m 700 "$3"
root=$(cd "$3" && pwd -P)
shift 3
case "$bin" in /*) ;; *) echo "Pass an absolute clpsi path"; exit 1 ;; esac
cd "$root"
export CLPSI_HOME="$root/client" HOME="$root"
unset CLPSI_PSIDE_SDK PSIDK_HOME
server() { PATH=/nonexistent "$bin" -a "$origin" "$@" pside sdk use --report json; }
local_cli() { PATH=/nonexistent "$bin" pside "$@"; }

server "$@" > sdk.json
test ! -e client/session.json
local_cli sdk status --offline
local_cli new sample --template cpp --account limitdemo --offline
local_cli build sample --out release --zip release.zip --release --offline --measure-gas
local_cli verify release.zip --record release.pside.json --offline --report json --measure-gas > verified.json
grep -Eq '"ok" *: *true' verified.json
fuel=$(sed -n 's/.*"compilerFuel" *: *\([0-9]*\).*/\1/p' verified.json)
test "$fuel" -gt 1
local_cli build sample --out exact --gas-limit "$fuel" --offline --zip exact.zip
cmp release.zip exact.zip
if local_cli build sample --out exhausted --offline --gas-limit "$((fuel-1))"; then exit 1; fi
test ! -e exhausted
printf 'tampered' >>release/site/index.html
if local_cli verify release --offline --report json > changed.json; then exit 1; fi
grep -Eq '"status" *: *"mismatch"' changed.json
cp sample/pside.lock original.lock
sed 's/"sdk" *: *"[0-9a-f]*"/"sdk":"invalid"/' original.lock >sample/pside.lock
if local_cli build sample --out bad --offline; then exit 1; fi
test ! -e bad
cp original.lock sample/pside.lock
local_cli sdk reset
echo "Native install, offline build, record verification, fuel cap, lock and tamper checks passed"
