#!/bin/bash
# The terminal client's live drivers, whole, as one landing check:
#
#   rust/clpsi/tests/wallet_test.py --tcp   the wallet and the client, phase by phase
#   rust/clpsi/tests/pty_test.py            the interactive terminal in a pseudo-terminal; its last phase
#                                           (P11) is sending in the background, end to end: the question on
#                                           the screen, "Not now", `clpsi background on|off`, one transaction
#                                           applied with no key pressed (read from the chain), what the
#                                           person is told, and a second person of the home asked afresh
#   rust/clpsi/tests/exchange_test.py       the exchange's plugin and view
#   rust/clpsi/tests/landing_many_apps.py   the landing page with more than nine apps
#
#   clpsi-drivers.sh <tools-dir> [<scratch-dir> [port]]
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
#                <scratch-dir>/clpsi-drivers, which it makes. IT REFUSES TO
#                START IF THAT EXISTS.
#                Left out (or given as ""), the script makes a directory of
#                its own for the run, ${TMPDIR:-/tmp}/clpsi-drivers.XXXXXX,
#                and everything it writes is in that.
#                Either way the directory's path is at most 50 bytes and has
#                no `_` and no blank (the homes' sockets must fit a socket
#                path, and a driver types a path of it into the terminal): a
#                longer TMPDIR is refused in words before anything starts.
#                The script removes nothing, ever: what a run leaves (logs,
#                chains, homes, the certificate authority) is the caller's to
#                look at.
# [port]         the first of four ports, one a chain (default 8760).
#
# Environment:
#   PSIBASE_HOST   the chains' host name, a name under .localhost
#                  [psibase.localhost]
#   PSIBASE_CA     the directory of the certificate authority that signs it
#                  (ca.pem, ca.key), as tools/page-load/boot-chain.sh takes
#                  it. NOT SET, the script makes a certificate authority of
#                  its own for the run, in its scratch (<scratch>/ca), and
#                  the chains and the drivers are given that one: no run
#                  reaches for one in somebody's home, a keychain or a
#                  browser's profile.
#   CLPSI_TARGET               where cargo builds clpsi and the modules
#                              [<scratch>/target: a cold build]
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
# Each driver writes to <scratch>/logs/<name>.log. The last
# lines printed are one a driver: its name, GREEN or RED, and its own last
# line. The exit status is 1 if a driver was red (each red one is named), 2 if
# the script could not start.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
TREE=$(cd "$HERE/../.." && pwd -P)
usage="usage: clpsi-drivers.sh <tools-dir> [<scratch-dir> [port]]"
[ $# -ge 1 ] && [ $# -le 3 ] || { echo "$usage" >&2; exit 2; }
[ -d "$1" ] || { echo "no tools directory at $1" >&2; exit 2; }
TOOLS=$(cd "$1" && pwd -P)
if [ -n "${2:-}" ]; then
    [ -d "$2" ] || { echo "no scratch directory at $2 (it is not made here: name one that exists, or none)" >&2; exit 2; }
    SCRATCH=$(cd "$2" && pwd -P)
    WORK="$SCRATCH/clpsi-drivers"
    WHERE="the scratch directory $2"
else
    # A directory of this run's own, where the caller's temporary files go. (Made after every check below.)
    TEMP=${TMPDIR:-/tmp}
    [ -d "$TEMP" ] || { echo "no temporary directory at $TEMP (TMPDIR)" >&2; exit 2; }
    SCRATCH=$(cd "$TEMP" && pwd -P)
    WORK="$SCRATCH/clpsi-drivers.XXXXXX"
    WHERE="the temporary directory $TEMP (TMPDIR)"
fi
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
case "$SCRATCH/" in "$OWN"/*) echo "$WHERE is in $OWN: refused" >&2; exit 2;; esac
# (Each root as it is named and as it resolves; a TMPDIR with a blank in it is refused below, by the path.)
under_temp=no
for root in /tmp /private/tmp /var/tmp "${TMPDIR:-/tmp}"; do
    real=$( (cd "$root" 2>/dev/null && pwd -P) || echo "$root")
    case "$SCRATCH/" in "$real"/*) under_temp=yes;; esac
done
[ "$under_temp" = yes ] || { echo "$WHERE ($SCRATCH) is under no temporary directory (/tmp, /var/tmp, TMPDIR): the drivers start no vault for a home there" >&2; exit 2; }

# A home's broker listens at <home>/broker/<16 digits>.sock, and a socket's path is at most 104 bytes (macOS;
# 108 on Linux): the chains here have one-letter names (w, p, x, m: <chain>-homes/<user> are the homes), and a
# scratch whose path leaves no room is refused before anything is started.
[ ${#WORK} -le 50 ] || { echo "$WORK is ${#WORK} bytes long: at most 50, or the homes' sockets do not fit a socket path (104 bytes). $WHERE is too long a path: name a shorter one (TMPDIR, or the scratch directory)." >&2; exit 2; }
# (wallet_test.py types the path of a file beside its chain into the terminal, where `_` is the space key.)
case "$WORK" in *_*|*[[:space:]]*) echo "$WORK has a \`_\` or a blank in it: a driver types a path under it into the terminal, where \`_\` is the space key. Name a scratch (TMPDIR, or the scratch directory) with neither." >&2; exit 2;; esac
[ -z "${2:-}" ] || [ ! -e "$WORK" ] || { echo "$WORK exists: this script starts only with a scratch of its own and removes nothing. Name another scratch directory, or move that one away yourself." >&2; exit 2; }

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
# The certificate authority: the one that is named, or (below, once the scratch is made) one of this run's own.
if [ -n "${PSIBASE_CA:-}" ]; then
    [ -f "$PSIBASE_CA/ca.pem" ] || { echo "PSIBASE_CA is $PSIBASE_CA, which has no ca.pem: name the directory of the certificate authority the chains are booted with, or none (the run then makes its own)" >&2; exit 2; }
else
    command -v openssl > /dev/null || { echo "PSIBASE_CA is not set and there is no openssl to make a certificate authority for the run with" >&2; exit 2; }
fi

DRIVERS_DIR=${CLPSI_DRIVERS_DIR:-$TREE/rust/clpsi/tests}
DRIVERS=${CLPSI_DRIVERS:-wallet_test pty_test exchange_test landing_many_apps}
for name in $DRIVERS; do
    case "$name" in wallet_test|pty_test|exchange_test|landing_many_apps) ;; *) echo "no driver called $name" >&2; exit 2;; esac
    [ -f "$DRIVERS_DIR/$name.py" ] || { echo "no $name.py in $DRIVERS_DIR" >&2; exit 2; }
done

if [ -n "${2:-}" ]; then
    mkdir "$WORK" || { echo "could not make $WORK" >&2; exit 2; }
else
    WORK=$(mktemp -d "$WORK") || { echo "could not make a scratch directory in $SCRATCH" >&2; exit 2; }
fi
mkdir "$WORK/logs" || { echo "could not make $WORK/logs" >&2; exit 2; }
echo "scratch: $WORK"

scratch_ca() {  # scratch_ca <dir>: a certificate authority for this run only (ca.key, ca.pem), in the scratch
    mkdir "$1" || return 1
    printf '[req]\ndistinguished_name = dn\nprompt = no\nx509_extensions = v3_ca\n[dn]\nCN = clpsi-drivers scratch CA\n[v3_ca]\nbasicConstraints = critical, CA:TRUE\nkeyUsage = critical, keyCertSign, cRLSign\nsubjectKeyIdentifier = hash\n' > "$1/ca.cnf"
    openssl ecparam -name prime256v1 -genkey -noout -out "$1/ca.key" &&
        openssl req -x509 -new -key "$1/ca.key" -days 30 -config "$1/ca.cnf" -out "$1/ca.pem"
}
if [ -z "${PSIBASE_CA:-}" ]; then
    scratch_ca "$WORK/ca" > "$WORK/logs/scratch-ca.log" 2>&1
    PSIBASE_CA="$WORK/ca"
    echo "ca:      $PSIBASE_CA (made for this run; PSIBASE_CA names another)"
else
    echo "ca:      $PSIBASE_CA"
fi
# (Looked at again whoever made it: a chain booted with no authority reaches for a default, and a driver hangs on it.)
[ -s "$PSIBASE_CA/ca.pem" ] || { echo "RED: no certificate authority in $PSIBASE_CA (no ca.pem): the one for this run could not be made, see $WORK/logs/scratch-ca.log" >&2; exit 2; }
export PSIBASE_CA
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
# (wallet_test.py: the landing page's screens, as it saw them.)
export CLPSI_LANDING_SCREENS="$WORK/logs/landing-screens.txt"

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
