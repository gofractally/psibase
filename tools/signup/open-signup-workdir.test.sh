#!/bin/bash
# open-signup.sh keeps its scratch files in a directory of its own under
# TMPDIR, and removes it when it ends, however it ends.
#
#   bash tools/signup/open-signup-workdir.test.sh
#
# No node is needed: `curl` is a stand-in that notes what TMPDIR holds while
# the script runs, and then fails, which ends the script at its first request.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
ROOT=$(mktemp -d "${TMPDIR:-/tmp}/open-signup-test.XXXXXX")
trap 'rm -rf -- "$ROOT"' EXIT
mkdir "$ROOT/bin" "$ROOT/tmp"
cat > "$ROOT/bin/curl" <<STUB
#!/bin/bash
ls "$ROOT/tmp" > "$ROOT/during"
exit 7
STUB
chmod +x "$ROOT/bin/curl"
before=$(ls -d /tmp/open-signup.* 2>/dev/null | sort || true)

fail() { echo "FAIL $1" >&2; exit 1; }
if PATH="$ROOT/bin:$PATH" TMPDIR="$ROOT/tmp" bash "$HERE/open-signup.sh" --billing vserver --from prod "$ROOT/no-socket" test.localhost /usr/bin/false > "$ROOT/out" 2>&1; then
    fail "the script succeeded with no node"
fi
grep -q '^open-signup\.' "$ROOT/during" || fail "the work directory was not under TMPDIR while the script ran: $(cat "$ROOT/during")"
[ -z "$(ls -A "$ROOT/tmp")" ] || fail "the work directory was left behind: $(ls "$ROOT/tmp")"
after=$(ls -d /tmp/open-signup.* 2>/dev/null | sort || true)
[ "$before" = "$after" ] || fail "a directory was made in /tmp though TMPDIR names another place"
# (TMPDIR with a trailing slash, as macOS sets it.)
if PATH="$ROOT/bin:$PATH" TMPDIR="$ROOT/tmp/" bash "$HERE/open-signup.sh" --billing vserver --from prod "$ROOT/no-socket" test.localhost /usr/bin/false > "$ROOT/out" 2>&1; then
    fail "the script succeeded with no node"
fi
grep -q '^open-signup\.' "$ROOT/during" || fail "TMPDIR with a trailing slash was not honoured"
[ -z "$(ls -A "$ROOT/tmp")" ] || fail "the work directory was left behind: $(ls "$ROOT/tmp")"
echo "ok   open-signup.sh works under TMPDIR and leaves nothing"
