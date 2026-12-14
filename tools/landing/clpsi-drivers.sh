#!/bin/bash
# The terminal client's live drivers, whole, as one landing check:
#
#   rust/clpsi/tests/wallet_test.py --tcp   the wallet and the client, phase by phase
#   rust/clpsi/tests/pty_test.py            the interactive terminal in a pseudo-terminal
#   rust/clpsi/tests/exchange_test.py       the exchange's plugin and view
#   rust/clpsi/tests/landing_many_apps.py   the landing page with more than nine apps
#
#   clpsi-drivers.sh <tools-dir> <scratch-dir> [port]
#
# WHEN: a change that touches rust/clpsi, rust/psibase_client_plugin, an
# app's cli-view or an app's client-plugin runs these four WHOLE before it
# lands (they are in no default test pattern: `ctest -L live`, or this
# script). A change to what the terminal shows broke three of them unseen
# once, because nothing ran them.
#
# <tools-dir>    what a chain is booted from: rust/release/psibase,
#                share/psibase/packages and the Rust node, as `psinode-rs`
#                there or where a build directory has it
#                (rust/rust-node-target/release/psinode-rs). PSINODE_BIN
#                names another. It is started as a TEST NODE
#                (--insecure-test-mode, its vault unlocked with no passkey:
#                tools/page-load/boot-chain.sh does it), which only the
#                Rust node is.
# <scratch-dir>  an existing directory UNDER A TEMPORARY DIRECTORY (/tmp,
#                /var/tmp, $TMPDIR): the drivers start a vault only for a home
#                there. Everything this script writes is in
#                <scratch-dir>/clpsi-drivers (at most 50 bytes of path: the
#                homes' sockets must fit), which it makes. IT REFUSES TO
#                START IF THAT EXISTS, and it removes nothing, ever: what a
#                run leaves (logs, chains, homes) is the caller's to look at.
# [port]         the first of four ports, one a chain (default 8760).
#
# Environment:
#   PSIBASE_HOST   the chains' host name, a name under .localhost
#                  [psibase.localhost]
#   PSIBASE_CA     the directory of the certificate authority that signs it
#                  (ca.pem, ca.key), as tools/page-load/boot-chain.sh takes
#                  it. MUST BE GIVEN: this script has no default for it, so
#                  that no run reaches for one in somebody's home.
#   CLPSI_TARGET               where cargo builds clpsi and the modules
#                              [<scratch-dir>/clpsi-drivers/target: a cold build]
#   CLPSI_DRIVERS              the drivers to run, by name, in the order above
#                              [wallet_test pty_test exchange_test landing_many_apps]
#   CLPSI_DRIVERS_DIR          where the drivers are [rust/clpsi/tests of this tree]
#
# The node is reached over https and its unix socket only. No home of a
# person is used: the drivers make their homes beside their chains, and the
# script stops if CLPSI_HOME names ~/.clpsi or anything in it. The vault of
# every home is LOCKED unless a driver unlocks it with its own test password
# (wallet_test.py's `unlock_vault`); landing_many_apps.py runs with its home's
# vault locked from its first step to its last.
#
# Each driver writes to <scratch-dir>/clpsi-drivers/logs/<name>.log. The last
# lines printed are one a driver: its name, GREEN or RED, and its own last
# line. The exit status is 1 if a driver was red (each red one is named), 2 if
# the script could not start.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
TREE=$(cd "$HERE/../.." && pwd -P)
usage="usage: clpsi-drivers.sh <tools-dir> <scratch-dir> [port]"
[ $# -ge 2 ] && [ $# -le 3 ] || { echo "$usage" >&2; exit 2; }
[ -d "$1" ] || { echo "no tools directory at $1" >&2; exit 2; }
[ -d "$2" ] || { echo "no scratch directory at $2 (it is not made here: name one that exists)" >&2; exit 2; }
TOOLS=$(cd "$1" && pwd -P)
SCRATCH=$(cd "$2" && pwd -P)
PORT=${3:-8760}
case "$PORT" in ''|*[!0-9]*) echo "$usage  (the port is a number)" >&2; exit 2;; esac

# No home of a person.
OWN=$( (cd "$HOME/.clpsi" 2>/dev/null && pwd -P) || echo "$HOME/.clpsi")
if [ -n "${CLPSI_HOME:-}" ]; then
    SAID=$( (cd "$CLPSI_HOME" 2>/dev/null && pwd -P) || echo "$CLPSI_HOME")
    case "$SAID/" in "$OWN"/*) echo "CLPSI_HOME is $CLPSI_HOME, the home of whoever runs this ($OWN): refused" >&2; exit 2;; esac
fi
# (The drivers that make their own homes take none from outside.)
unset CLPSI_HOME
case "$SCRATCH/" in "$OWN"/*) echo "the scratch directory $SCRATCH is in $OWN: refused" >&2; exit 2;; esac
TEMP_ROOTS="/tmp /private/tmp /var/tmp ${TMPDIR:-/tmp}"
under_temp=no
for root in $TEMP_ROOTS; do
    real=$( (cd "$root" 2>/dev/null && pwd -P) || echo "$root")
    case "$SCRATCH/" in "$real"/*) under_temp=yes;; esac
done
[ "$under_temp" = yes ] || { echo "the scratch directory $SCRATCH is under no temporary directory ($TEMP_ROOTS): the drivers start no vault for a home there" >&2; exit 2; }

WORK="$SCRATCH/clpsi-drivers"
# A home's broker listens at <home>/broker/<16 digits>.sock, and a socket's path is at most 104 bytes (macOS):
# the chains here have one-letter names (w, p, x, m: <chain>-homes/<user> are the homes), and a scratch
# directory whose path leaves no room is refused before anything is started.
[ ${#WORK} -le 50 ] || { echo "$WORK is ${#WORK} bytes long: at most 50, or the homes' sockets do not fit a socket path. Name a shorter scratch directory." >&2; exit 2; }
[ ! -e "$WORK" ] || { echo "$WORK exists: this script starts only with a scratch of its own and removes nothing. Name another scratch directory, or move that one away yourself." >&2; exit 2; }

PSIBASE="$TOOLS/rust/release/psibase"
[ -x "$PSIBASE" ] && [ -d "$TOOLS/share/psibase/packages" ] || { echo "no rust/release/psibase or no share/psibase/packages in $TOOLS" >&2; exit 2; }
if [ -z "${PSINODE_BIN:-}" ]; then
    for node in "$TOOLS/psinode-rs" "$TOOLS/rust/rust-node-target/release/psinode-rs"; do
        if [ -x "$node" ]; then PSINODE_BIN=$node; break; fi
    done
fi
[ -n "${PSINODE_BIN:-}" ] && [ -x "$PSINODE_BIN" ] || { echo "no node in $TOOLS (psinode-rs or rust/rust-node-target/release/psinode-rs) and PSINODE_BIN names none" >&2; exit 2; }
export PSINODE_BIN
export PSINODE_RS_PREFIX=${PSINODE_RS_PREFIX:-$TOOLS}
HOST=${PSIBASE_HOST:-psibase.localhost}
case "$HOST" in *.localhost) ;; *) echo "PSIBASE_HOST is $HOST: a name under .localhost is needed" >&2; exit 2;; esac
export PSIBASE_HOST=$HOST
[ -n "${PSIBASE_CA:-}" ] && [ -f "$PSIBASE_CA/ca.pem" ] || { echo "PSIBASE_CA is not set or has no ca.pem: name the directory of the certificate authority the chains are booted with (there is no default)" >&2; exit 2; }
export PSIBASE_CA

DRIVERS_DIR=${CLPSI_DRIVERS_DIR:-$TREE/rust/clpsi/tests}
DRIVERS=${CLPSI_DRIVERS:-wallet_test pty_test exchange_test landing_many_apps}
for name in $DRIVERS; do
    case "$name" in wallet_test|pty_test|exchange_test|landing_many_apps) ;; *) echo "no driver called $name" >&2; exit 2;; esac
    [ -f "$DRIVERS_DIR/$name.py" ] || { echo "no $name.py in $DRIVERS_DIR" >&2; exit 2; }
done

mkdir "$WORK" "$WORK/logs" || { echo "could not make $WORK" >&2; exit 2; }
echo "scratch: $WORK"
echo "tools:   $TOOLS   node: $PSINODE_BIN"

# clpsi, the vault's module and the modules `--dev` names: one build.
TARGET=${CLPSI_TARGET:-$WORK/target}
APPS="$WORK/apps"
echo "build:   rust/clpsi/dev-build.sh into $APPS (cargo in $TARGET), log $WORK/logs/dev-build.log"
if ! TARGET="$TARGET" bash "$TREE/rust/clpsi/dev-build.sh" "$APPS" > "$WORK/logs/dev-build.log" 2>&1; then
    echo "RED: the build (rust/clpsi/dev-build.sh) failed: see $WORK/logs/dev-build.log" >&2
    exit 1
fi
CLPSI="$TARGET/rust/release/clpsi"
[ -x "$CLPSI" ] || { echo "RED: the build left no clpsi at $CLPSI" >&2; exit 1; }

# What every driver is given. Each has a chain, a port and homes of its own.
export CLPSI CLPSI_NODE="$TOOLS" CLPSI_DEV="$APPS/tokens" CLPSI_ECHO="$APPS/echo" CLPSI_APPS="$APPS" CLPSI_HOST="$HOST"
# (exchange_test.py: the Exchange package of the tool set, and the exchange's modules of this build.)
export EXCHANGE_PSI="$TOOLS/share/psibase/packages/Exchange.psi" EXCHANGE_DEV="$APPS/exchange"

red=""
summary=""
said() {  # said <name> <status of the driver>: its line of the summary
    local last
    last=$(grep -v '^[[:space:]]*$' "$WORK/logs/$1.log" | tail -1 | cut -c1-200)
    if [ "$2" -eq 0 ]; then
        summary="$summary$1: GREEN: $last"$'\n'
    else
        red="$red $1"
        summary="$summary$1: RED (exit $2): $last"$'\n'
    fi
}

own_chain() {  # own_chain <name> <port> <chain> [option]: a driver that boots its chain itself
    echo "run:     $1.py ${4:-} (chain $WORK/$3, port $2), log $WORK/logs/$1.log"
    CLPSI_PORT=$2 CLPSI_CHAIN="$WORK/$3" python3 -u "$DRIVERS_DIR/$1.py" ${4:-} > "$WORK/logs/$1.log" 2>&1
    said "$1" $?
}

many_apps() {  # landing_many_apps.py: a running chain, and a scratch home with a user signed in
    local port=$1 chain="$WORK/m" home="$WORK/m-homes/walker" log="$WORK/logs/landing_many_apps.log" pid status
    echo "run:     landing_many_apps.py (chain $chain, port $port), log $log"
    local node=(-a "http://$HOST/" --proxy "unix:$chain/socket")
    (
        set -e
        bash "$TREE/tools/page-load/boot-chain.sh" "$TOOLS" "$port" "$chain"
        mkdir -p "$home"
        export CLPSI_HOME="$home" CLPSI_PASSPHRASE='not a secret: a test' CLPSI_PASSPHRASE_STORE=file CLPSI_NO_BROWSER=1
        # The home's vault, unlocked with a test password for as long as the user is made (a key in the vault,
        # an account on that key, a session). The driver ends that vault process before its first step.
        printf '%s\n' 'not a secret: a test vault' | "$CLPSI" vault unlock --password-stdin
        "$CLPSI" "${node[@]}" key generate walker > "$home/walker.pub"
        "$PSIBASE" create -k "$home/walker.pub" walker "${node[@]}"
        "$CLPSI" "${node[@]}" login walker
    ) > "$log" 2>&1
    status=$?
    if [ $status -eq 0 ]; then
        CLPSI_HOME="$home" CLPSI_PASSPHRASE='not a secret: a test' CLPSI_NODE_ARGS="-a http://$HOST/ --proxy unix:$chain/socket" \
            python3 -u "$DRIVERS_DIR/landing_many_apps.py" >> "$log" 2>&1
        status=$?
    else
        echo "the chain or the signed-in home could not be made (above)" >> "$log"
    fi
    # What this function started is ended by the pids it wrote for itself: the home's vault and broker, the node.
    CLPSI_HOME="$home" "$CLPSI" "${node[@]}" broker stop > /dev/null 2>&1
    CLPSI_HOME="$home" "$CLPSI" vault stop > /dev/null 2>&1
    pid=$(cat "$chain/psinode.pid" 2>/dev/null)
    case "$pid" in ''|*[!0-9]*) ;; *) kill "$pid" 2>/dev/null;; esac
    said landing_many_apps $status
}

offset=0
for name in wallet_test pty_test exchange_test landing_many_apps; do
    case " $DRIVERS " in
        *" $name "*)
            case "$name" in
                # (--tcp: also over https on the chain's port, with the certificate authority of PSIBASE_CA.)
                wallet_test) own_chain "$name" $((PORT + offset)) w --tcp;;
                pty_test) own_chain "$name" $((PORT + offset)) p;;
                exchange_test) own_chain "$name" $((PORT + offset)) x;;
                landing_many_apps) many_apps $((PORT + offset));;
            esac;;
    esac
    offset=$((offset + 1))
done

echo
printf '%s' "$summary"
if [ -n "$red" ]; then
    echo "RED:$red   (logs in $WORK/logs)"
    exit 1
fi
echo "all green: $DRIVERS"
