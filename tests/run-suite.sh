#!/usr/bin/env bash
# Runs the tests of a build directory so that the run leaves nothing behind.
#
#   tests/run-suite.sh <build-dir> [ctest arguments...]
#   tests/run-suite.sh build -j4 --output-on-failure --timeout 600
#
# A test removes what it creates when it ends, passed or failed. What it
# cannot do is clean up after being killed: by ctest's time limit, by a
# crash, by a signal. What it had made then stays where it was made (the
# database of one test chain is some hundred megabytes). So the whole run
# gets ONE folder of its own, every test's temporary folder ($TMPDIR) is that
# folder, and when ctest has ended this script
#
#   1. stops what the run started and left running (a node whose test was
#      killed);
#   2. names what was left in the folder, with its size. When every test
#      passed, anything left fails the run: a test that leaves files behind
#      is a defect even when it passes;
#   3. removes the folder, by its path.
#
# A run that is interrupted (INT, TERM, HUP) ends the same way: ctest and
# its tests are stopped first.
#
# PSIBASE_TEST_KEEP=1 keeps the folder of a run that failed or was
# interrupted and prints its path, for looking at what a test left. Off by
# default. The folder of a run that passed is removed all the same.
#
# PSIBASE_TEST_ROOT=<dir> is where the run's folder is made, as
# <dir>/psr-XXXXXX. The default is /tmp, and not $TMPDIR, because the path
# has to be short: tests put the sockets of their nodes under it, and the
# path of a socket is at most 103 bytes on macOS and 107 on Linux ($TMPDIR on
# macOS is 49 bytes before a test has added anything). A run whose folder
# would be longer than 64 bytes, as the path resolves, is refused. That
# leaves a test 35 bytes below the folder for a socket's path to stay under
# 100; the longest the tests make today is 29
# (/psibase-delta-socketNNNNNN/s), and a node of the Python tests' cluster
# takes 24 (/tmpXXXXXXXX/soft/socket).
#
# Some entries need a shorter folder than that and refuse a longer one
# themselves (SHORT_ENTRIES below; the default root is short enough for
# them). When the run's folder is too long for one of them and the run
# includes it, the script says so before ctest starts, and goes on: every
# other entry runs as it would.
#
# Exit status: that of ctest if it failed; otherwise 3 if anything was left
# behind; otherwise 0. 2 for a wrong call or a refused folder; 128 + the
# signal's number for an interrupted run.
set -u

if [ $# -lt 1 ] || [ ! -f "$1/CTestTestfile.cmake" ]; then
   echo "usage: $0 <build-dir> [ctest arguments...]" >&2
   exit 2
fi
build="$1"
shift

# Entries that refuse a temporary folder whose resolved path is longer than
# SHORT_BYTES. None today. The one there was, psicl-drivers
# (tools/landing/psicl-drivers.sh: 50 bytes for
# <folder>/psicl-drivers.XXXXXX, or its homes' sockets do not fit), is no
# entry on this tree, which cannot build what that script needs; an entry
# that returns is named here again.
SHORT_ENTRIES=''
SHORT_BYTES=29

root="${PSIBASE_TEST_ROOT:-/tmp}"
if [ ! -d "$root" ]; then
   echo "run-suite: $root is not a folder (PSIBASE_TEST_ROOT)" >&2
   exit 2
fi
# The folder of the run; empty until it is made.
run=
# ctest runs in a process group of its own (its id is ctest's process id),
# so that the run can be stopped as one: ctest, its tests, what they started.
group=

# Stops what is left of the run: asked first, killed after ten seconds.
stop_run()
{
   [ -n "$group" ] || return 0
   kill -0 -- "-$group" 2> /dev/null || return 0
   kill -TERM -- "-$group" 2> /dev/null
   local waited=0
   while kill -0 -- "-$group" 2> /dev/null && [ "$waited" -lt 100 ]; do
      sleep 0.1
      waited=$((waited + 1))
   done
   kill -KILL -- "-$group" 2> /dev/null
   wait "$group" 2> /dev/null
   return 0
}

# Names what the run left in its folder, the largest first. Status 0 if
# there was anything.
left_behind()
{
   local left
   left="$(ls -A "$run")"
   [ -n "$left" ] || return 1
   echo "run-suite: the run left these behind in $run (KiB, name):" >&2
   (cd "$run" && du -sk -- * .[!.]* 2> /dev/null | sort -rn | head -50) >&2
   echo "run-suite: $(printf '%s\n' "$left" | wc -l | tr -d ' ') entries, $(du -sk "$run" | cut -f1) KiB in all" >&2
   return 0
}

# Removes the folder, or keeps it where that was asked for, and ends.
finish()
{
   if [ "$1" -ne 0 ] && [ -n "${PSIBASE_TEST_KEEP:-}" ] && [ "${PSIBASE_TEST_KEEP}" != 0 ]; then
      echo "run-suite: PSIBASE_TEST_KEEP is set; kept $run"
   else
      rm -rf -- "$run"
   fi
   exit "$1"
}

interrupted()
{
   trap '' INT TERM HUP
   echo "run-suite: interrupted (SIG$1): stopping the tests" >&2
   # (before the folder was made there is nothing to stop or remove)
   [ -n "$run" ] || exit $((128 + $2))
   stop_run
   left_behind
   finish $((128 + $2))
}
trap 'interrupted INT 2' INT
trap 'interrupted TERM 15' TERM
trap 'interrupted HUP 1' HUP

run="$(mktemp -d "${root%/}/psr-XXXXXX")" || exit 2
case "$run" in
   /*) ;;
   *) run="$PWD/$run" ;;
esac
# (As the path resolves: /tmp is /private/tmp on macOS, and a test that
# resolves its paths works under the longer one.)
resolved="$(cd "$run" && pwd -P)"
bytes="$(printf '%s' "$resolved" | wc -c | tr -d ' ')"
if [ "$bytes" -gt 64 ]; then
   rmdir "$run"
   echo "run-suite: the folder of the run would be $resolved: $bytes bytes, and" >&2
   echo "run-suite: more than 64 leaves the tests' socket paths too little room." >&2
   echo "run-suite: Name a shorter place with PSIBASE_TEST_ROOT (default /tmp)." >&2
   exit 2
fi
echo "run-suite: temporary folder of this run: $run"
if [ "$bytes" -gt "$SHORT_BYTES" ]; then
   selected="$(cd "$build" && ctest -N "$@" 2> /dev/null)"
   for entry in $SHORT_ENTRIES; do
      if printf '%s\n' "$selected" | grep -q "^ *Test *#[0-9]*: $entry\$"; then
         echo "run-suite: WARNING: $entry needs a temporary folder of at most $SHORT_BYTES bytes" >&2
         echo "run-suite: and this run's is $bytes: expect it to fail. The default root, /tmp," >&2
         echo "run-suite: is short enough." >&2
      fi
   done
fi

set -m
(cd "$build" && TMPDIR="$run" exec ctest "$@") < /dev/null &
group=$!
set +m
wait "$group"
status=$?

trap '' INT TERM HUP
if kill -0 -- "-$group" 2> /dev/null; then
   echo "run-suite: the run left processes running; stopping them:" >&2
   pgrep -l -g "$group" >&2
   stop_run
fi
if left_behind && [ "$status" -eq 0 ]; then
   echo "run-suite: FAILED: every test passed and the run left files behind" >&2
   status=3
fi
finish "$status"
