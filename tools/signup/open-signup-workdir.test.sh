#!/bin/bash
# open-signup.sh keeps its scratch files in a directory of its own under
# TMPDIR, and that directory is gone when the script ends, however it ends:
# after a run that fails at its first request, and after a run to the end,
# which wrote every scratch file the script has. The script removes the
# files it made one by one, by name, and then the directory; so a file it
# did NOT make stays, with the directory, and the script says where.
#
#   bash tools/signup/open-signup-workdir.test.sh
#
# No node is needed: `curl`, the psibase command and `sleep` are stand-ins.
# `curl` notes what TMPDIR holds while the script runs. What this test made
# is removed the same way, file by file and then its directories.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
ROOT=$(mktemp -d "${TMPDIR:-/tmp}/open-signup-test.XXXXXX")
tidy() {
    rm -f -- "$ROOT/bin/curl" "$ROOT/bin/psibase" "$ROOT/bin/sleep" "$ROOT/during" "$ROOT/held" "$ROOT/out" "$ROOT/mode"
    rmdir -- "$ROOT/bin" "$ROOT/tmp" "$ROOT" 2>/dev/null || echo "left, with what this test did not make: $ROOT" >&2
}
trap tidy EXIT
mkdir "$ROOT/bin" "$ROOT/tmp"
# The stand-in for curl, in one of three ways ("$ROOT/mode"):
#   fails     notes what TMPDIR holds and fails: the script ends at its
#             first request
#   stranger  the same, and first puts a file of its own into the script's
#             directory
#   answers   answers as a node whose inviting account is ready, and at the
#             last request notes the files the script's directory holds
cat > "$ROOT/bin/curl" <<STUB
#!/bin/bash
ls "$ROOT/tmp" > "$ROOT/during"
mode=\$(cat "$ROOT/mode")
if [ "\$mode" = stranger ]; then
    for dir in "$ROOT/tmp"/open-signup.*; do : > "\$dir/stranger"; done
fi
[ "\$mode" = answers ] || exit 7
out= fmt= url= method=GET
while [ \$# -gt 0 ]; do
    case "\$1" in
        -o) out=\$2; shift;;
        -w) fmt=\$2; shift;;
        -X) method=\$2; shift;;
        -d|-H|--unix-socket) shift;;
        http://*) url=\$1;;
    esac
    shift
done
say() { if [ -n "\$out" ]; then printf '%s' "\$1" > "\$out"; else printf '%s' "\$1"; fi; }
case "\$method \$url" in
    "PUT http://x-signup.test.localhost/config") say '{}';;
    "GET http://x-signup.test.localhost/inviter") say '{"account":"signupsvc","key":"-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\n","ready":true}';;
    "POST http://x-signup.test.localhost/inviter/accept") say '{}';;
    "GET http://x-signup.test.localhost/status") ls "$ROOT/tmp"/open-signup.* > "$ROOT/held"; say '{"open":true,"providers":[]}';;
    *) exit 22;;
esac
[ -z "\$fmt" ] || printf '200'
STUB
cat > "$ROOT/bin/psibase" <<STUB
#!/bin/bash
[ "\$1" = push ] || exit 0
case "\$(cat)" in *get_billing_token*) printf '%s\n' '{"actionTraces":[{"action":{"method":"get_billing_token"},"retval":7}]}';; esac
STUB
cat > "$ROOT/bin/sleep" <<STUB
#!/bin/bash
exit 0
STUB
chmod +x "$ROOT/bin/curl" "$ROOT/bin/psibase" "$ROOT/bin/sleep"
before=$(ls -d /tmp/open-signup.* 2>/dev/null | sort || true)

fail() { echo "FAIL $1" >&2; [ ! -f "$ROOT/out" ] || sed 's/^/     | /' "$ROOT/out" >&2; exit 1; }
# Runs the script against the stand-in in this way, with this TMPDIR.
run() { # the stand-in's way, TMPDIR
    printf '%s' "$1" > "$ROOT/mode"
    rm -f -- "$ROOT/during" "$ROOT/held" "$ROOT/out"
    PATH="$ROOT/bin:$PATH" TMPDIR="$2" bash "$HERE/open-signup.sh" --billing vserver --from prod "$ROOT/no-socket" test.localhost "$ROOT/bin/psibase" > "$ROOT/out" 2>&1
}
nothing_left() { [ -z "$(ls -A "$ROOT/tmp")" ] || fail "the work directory was left behind $1: $(ls "$ROOT/tmp")"; }

# 1. A run that fails at its first request.
if run fails "$ROOT/tmp"; then fail "the script succeeded with no node"; fi
grep -q '^open-signup\.' "$ROOT/during" || fail "the work directory was not under TMPDIR while the script ran: $(cat "$ROOT/during")"
nothing_left "by a run that failed"
after=$(ls -d /tmp/open-signup.* 2>/dev/null | sort || true)
[ "$before" = "$after" ] || fail "a directory was made in /tmp though TMPDIR names another place"
# (TMPDIR with a trailing slash, as macOS sets it.)
if run fails "$ROOT/tmp/"; then fail "the script succeeded with no node"; fi
grep -q '^open-signup\.' "$ROOT/during" || fail "TMPDIR with a trailing slash was not honoured"
nothing_left "by a run that failed (TMPDIR with a trailing slash)"

# 2. A run to the end: every scratch file the script has was there at its
#    last request, and nothing is there after.
run answers "$ROOT/tmp" || fail "the script failed against a node that answers"
grep -q '^sign-up is open: ' "$ROOT/out" || fail "the script did not say sign-up is open"
[ "$(tr '\n' ' ' < "$ROOT/held")" = "accept.out config.out create.log inviter.pem push.log " ] \
    || fail "the scratch files at the script's last request were: $(tr '\n' ' ' < "$ROOT/held")"
nothing_left "by a run to the end"

# 3. A file the script did not make: it and the directory stay, the
#    script's own files do not, and the script says where the directory is.
if run stranger "$ROOT/tmp"; then fail "the script succeeded with no node"; fi
dir=$(ls "$ROOT/tmp")
case "$dir" in open-signup.*) ;; *) fail "one directory with the stranger's file was expected under TMPDIR, there is: $dir";; esac
[ "$(ls -A "$ROOT/tmp/$dir")" = stranger ] || fail "beside the stranger's file the directory holds: $(ls -A "$ROOT/tmp/$dir" | tr '\n' ' ')"
grep -q -F "is left: $ROOT/tmp/$dir" "$ROOT/out" || fail "the script did not say where it left its directory"
rm -f -- "$ROOT/tmp/$dir/stranger"
rmdir -- "$ROOT/tmp/$dir"

echo "ok   open-signup.sh works under TMPDIR, removes what it made and leaves what it did not"
