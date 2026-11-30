#!/usr/bin/env bash
# Simulates a distant, slower network between a browser and a node running on
# this machine, by delaying and rate-limiting real packets on the loopback
# interface. TCP and TLS handshakes, every request and WebSocket frames all
# pay the latency, as they would against a remote node.
#
#   netsim.sh start [profile] [options]   turn the simulation on
#   netsim.sh stop                        turn it off and restore everything
#   netsim.sh status                      say what is on and measure it
#   netsim.sh help                        print this text (also with no arguments)
#
# Profiles (round trip, down, up):
#   fiber    20 ms   500 Mbit/s  500 Mbit/s
#   cable    40 ms   100 Mbit/s   20 Mbit/s      (default)
#   far     150 ms    50 Mbit/s   20 Mbit/s      another continent
#   4g      100 ms    20 Mbit/s   10 Mbit/s
#   3g      300 ms   1.5 Mbit/s  0.75 Mbit/s
#
# Options (override the profile):
#   --rtt MS        round-trip latency in milliseconds
#   --down MBIT     node -> browser, Mbit/s (0 = unlimited)
#   --up MBIT       browser -> node, Mbit/s (0 = unlimited)
#   --loss PCT      packet loss in percent, each direction (default 0)
#   --port LIST     node ports to shape, comma separated (default 8080,8443)
#   --iface NAME    interface (default: loopback)
#   --dry-run       print the commands instead of running them
#
# Only TCP to or from the listed ports on that interface is affected.
# Anything else that talks to those ports over loopback (tests, upload
# scripts) is slowed too; a unix socket is not.
#
# Needs root (it asks through sudo). Nothing is installed and nothing
# survives a reboot.
#   macOS: dummynet pipes (dnctl) selected by rules in a pf anchor of its
#          own; the system's /etc/pf.conf rules stay loaded.
#   Linux: tc with netem on the interface's root qdisc.
set -euo pipefail

STATE=/tmp/psibase-netsim.state
ANCHOR=psibase-netsim
PIPE_UP=7371
PIPE_DOWN=7372

die() { echo "netsim: $*" >&2; exit 1; }
usage() { sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit "${1:-0}"; }

OS="$(uname -s)"
case "$OS" in
   Darwin) IFACE=lo0 ;;
   Linux) IFACE=lo ;;
   *) die "unsupported system: $OS" ;;
esac

RTT=40 DOWN=100 UP=20 LOSS=0 PORTS=8080,8443 DRY=0 PROFILE=cable
profile() {
   case "$1" in
      fiber) RTT=20 DOWN=500 UP=500 ;;
      cable) RTT=40 DOWN=100 UP=20 ;;
      far) RTT=150 DOWN=50 UP=20 ;;
      4g) RTT=100 DOWN=20 UP=10 ;;
      3g) RTT=300 DOWN=1.5 UP=0.75 ;;
      *) die "unknown profile: $1 (fiber, cable, far, 4g, 3g)" ;;
   esac
   PROFILE="$1"
}

CMD="${1:-help}"
[ $# -gt 0 ] && shift
ARGS=("$@")
while [ $# -gt 0 ]; do
   case "$1" in
      --rtt) RTT="$2"; PROFILE=custom; shift 2 ;;
      --down) DOWN="$2"; PROFILE=custom; shift 2 ;;
      --up) UP="$2"; PROFILE=custom; shift 2 ;;
      --loss) LOSS="$2"; shift 2 ;;
      --port) PORTS="$2"; shift 2 ;;
      --iface) IFACE="$2"; shift 2 ;;
      --dry-run) DRY=1; shift ;;
      -h | --help | help) usage ;;
      -*) die "unknown option: $1" ;;
      *) profile "$1"; shift ;;
   esac
done
[[ "$RTT" =~ ^[0-9]+$ ]] || die "--rtt takes whole milliseconds"
for v in "$DOWN" "$UP" "$LOSS"; do [[ "$v" =~ ^[0-9]+(\.[0-9]+)?$ ]] || die "not a number: $v"; done
[[ "$PORTS" =~ ^[0-9]+(,[0-9]+)*$ ]] || die "--port takes numbers separated by commas"
[[ "$IFACE" =~ ^[A-Za-z0-9._-]+$ ]] || die "bad interface name"
ONE_WAY=$((RTT / 2))

# Run a command, or show it
run() {
   if [ "$DRY" = 1 ]; then printf '+'; printf ' %q' "$@"; echo; else "$@"; fi
}
# Says, in plain words and before anything is changed, what is about to
# happen and why the password is wanted.
explain() {
   [ "${NETSIM_EXPLAINED:-}" = 1 ] && return 0
   echo "netsim: $CMD"
   echo
   if [ "$CMD" = start ]; then
      echo "This will slow down TCP traffic to and from port(s) $PORTS on $IFACE, to"
      echo "imitate a remote node:"
      echo "    round trip  $RTT ms  ($ONE_WAY ms added in each direction)"
      echo "    download    $([ "$(kbit "$DOWN")" = 0 ] && echo unlimited || echo "$DOWN Mbit/s")   (node -> browser)"
      echo "    upload      $([ "$(kbit "$UP")" = 0 ] && echo unlimited || echo "$UP Mbit/s")   (browser -> node)"
      echo "    packet loss $LOSS %"
      echo
      echo "What it changes, as root:"
      if [ "$OS" = Darwin ]; then
         echo "  - creates two dummynet pipes (dnctl pipe $PIPE_UP and $PIPE_DOWN) holding those limits"
         echo "  - reloads the packet filter's rules from /etc/pf.conf with one added line,"
         echo "    dummynet-anchor \"$ANCHOR\", and puts two rules in that anchor that send"
         echo "    the ports' traffic through the pipes"
         echo "  - turns the packet filter on if it is off (pfctl -E)"
      else
         echo "  - replaces the root queueing discipline of $IFACE with a 'prio' one that"
         echo "    treats ordinary traffic as before and has two extra netem queues"
         echo "  - adds tc filters that send the ports' traffic to those queues"
      fi
      echo
      echo "What it does not touch: other ports, other interfaces, unix sockets, any file."
      echo "Programs on this machine that use those ports over loopback are slowed too."
      if [ "$OS" = Darwin ]; then
         echo "If a VPN or Internet Sharing added its own pf anchors while running, reloading"
         echo "the rules can drop them until that service is restarted."
      fi
      echo "Nothing is installed; a reboot clears it. To undo it now: $0 stop"
   else
      echo "This removes what 'netsim.sh start' set up, as root:"
      if [ "$OS" = Darwin ]; then
         echo "  - empties the pf anchor \"$ANCHOR\" and reloads /etc/pf.conf as it is on disk"
         echo "  - releases its hold on the packet filter (pfctl -X), which turns the filter"
         echo "    off again if nothing else is using it"
         echo "  - deletes the dummynet pipes $PIPE_UP and $PIPE_DOWN"
      else
         echo "  - deletes the root queueing discipline it put on the interface, if it is"
         echo "    still the one it put there; the kernel's default comes back"
      fi
   fi
   echo
}
need_root() {
   [ "$DRY" = 1 ] && return 0
   explain
   if [ "$(id -u)" != 0 ]; then
      echo "Changing this needs root, so sudo may now ask for your password."
      echo "(Add --dry-run to see the exact commands without running anything.)"
      echo
      exec sudo NETSIM_EXPLAINED=1 "$0" "$CMD" ${ARGS[@]+"${ARGS[@]}"}
   fi
}
kbit() { awk -v m="$1" 'BEGIN { printf "%d", m * 1000 }'; }

# ---------------------------------------------------------------- macOS

mac_pipe() { # number, Mbit/s
   local args=(pipe "$1" config delay "$ONE_WAY")
   [ "$(kbit "$2")" != 0 ] && args+=(bw "$(kbit "$2")Kbit/s")
   [ "$LOSS" != 0 ] && args+=(plr "$(awk -v p="$LOSS" 'BEGIN { printf "%.4f", p / 100 }')")
   run dnctl "${args[@]}"
}

# The system's rules with one line added that hands dummynet decisions to
# our anchor. pf wants its sections in order, so the line goes with the
# other dummynet anchors if there are any, else ahead of the filter rules.
mac_main_rules() {
   awk -v line="dummynet-anchor \"$ANCHOR\"" '
      { rows[NR] = $0 }
      /^[ \t]*dummynet-anchor/ { last = NR }
      /^[ \t]*(anchor|pass|block|load)/ { if (!first) first = NR }
      END {
         if (!last && !first) { for (i = 1; i <= NR; i++) print rows[i]; print line; exit }
         for (i = 1; i <= NR; i++) {
            if (!last && i == first) print line
            print rows[i]
            if (i == last) print line
         }
      }' /etc/pf.conf
}

mac_start() {
   [ -f "$STATE" ] && mac_stop quiet
   mac_pipe "$PIPE_UP" "$UP"
   mac_pipe "$PIPE_DOWN" "$DOWN"
   local rules="dummynet out quick on $IFACE proto tcp from any to any port { $PORTS } pipe $PIPE_UP
dummynet out quick on $IFACE proto tcp from any port { $PORTS } to any pipe $PIPE_DOWN"
   if [ "$DRY" = 1 ]; then
      echo "+ pfctl -f <(/etc/pf.conf plus: dummynet-anchor \"$ANCHOR\")"
      echo "+ pfctl -a $ANCHOR -f - <<<'$rules'"
      echo "+ pfctl -E"
      return
   fi
   mac_main_rules | pfctl -q -f - 2>/dev/null || die "could not load the pf rules"
   echo "$rules" | pfctl -q -a "$ANCHOR" -f - 2>/dev/null || die "could not load the anchor's rules"
   # -E turns pf on if it is off and gives a token; releasing the token at
   # stop turns it off again only if nobody else is using it.
   local token
   token="$(pfctl -E 2>&1 | awk '/Token/ { print $NF }')"
   { echo "os=Darwin"; echo "token=$token"; echo "iface=$IFACE"; echo "ports=$PORTS"
     echo "summary=$SUMMARY"; } >"$STATE"
}

mac_stop() {
   if [ "$DRY" = 1 ]; then
      echo "+ pfctl -a $ANCHOR -F all; pfctl -f /etc/pf.conf; pfctl -X <token>"
      echo "+ dnctl pipe delete $PIPE_UP; dnctl pipe delete $PIPE_DOWN"
      return
   fi
   pfctl -q -a "$ANCHOR" -F all 2>/dev/null || true
   pfctl -q -f /etc/pf.conf 2>/dev/null || true
   local token=""
   [ -f "$STATE" ] && token="$(awk -F= '$1 == "token" { print $2 }' "$STATE")"
   [ -n "$token" ] && pfctl -q -X "$token" 2>/dev/null || true
   dnctl -q pipe delete "$PIPE_UP" 2>/dev/null || true
   dnctl -q pipe delete "$PIPE_DOWN" 2>/dev/null || true
   rm -f "$STATE"
   [ "${1:-}" = quiet ] || echo "netsim: off"
}

# ---------------------------------------------------------------- Linux
#
# A prio qdisc with two extra bands that ordinary traffic never uses; a
# filter sends the node's ports there, and each band is a netem queue.

netem_args() { # Mbit/s
   local args=(delay "${ONE_WAY}ms")
   [ "$(kbit "$1")" != 0 ] && args+=(rate "$(kbit "$1")kbit")
   [ "$LOSS" != 0 ] && args+=(loss "${LOSS}%")
   echo "${args[@]}"
}

linux_start() {
   command -v tc >/dev/null || die "tc not found (install iproute2)"
   [ -f "$STATE" ] && linux_stop quiet
   if [ "$DRY" = 0 ]; then
      local root
      root="$(tc qdisc show dev "$IFACE" | awk '$3 != "0:" && /root/ { print $2; exit }')"
      case "$root" in
         "" | noqueue | pfifo_fast | fq_codel | fq | mq) ;;
         *) die "$IFACE already has a '$root' queueing discipline; not replacing it" ;;
      esac
   fi
   # shellcheck disable=SC2046
   {
      run tc qdisc replace dev "$IFACE" root handle 1: prio bands 5 \
         priomap 1 2 2 2 1 2 0 0 1 1 1 1 1 1 1 1
      run tc qdisc add dev "$IFACE" parent 1:4 handle 40: netem $(netem_args "$UP") limit 10000
      run tc qdisc add dev "$IFACE" parent 1:5 handle 50: netem $(netem_args "$DOWN") limit 10000
   }
   local port
   for port in ${PORTS//,/ }; do
      run tc filter add dev "$IFACE" parent 1: protocol ip prio 1 u32 \
         match ip protocol 6 0xff match ip dport "$port" 0xffff flowid 1:4
      run tc filter add dev "$IFACE" parent 1: protocol ip prio 1 u32 \
         match ip protocol 6 0xff match ip sport "$port" 0xffff flowid 1:5
      run tc filter add dev "$IFACE" parent 1: protocol ipv6 prio 2 u32 \
         match ip6 protocol 6 0xff match ip6 dport "$port" 0xffff flowid 1:4
      run tc filter add dev "$IFACE" parent 1: protocol ipv6 prio 2 u32 \
         match ip6 protocol 6 0xff match ip6 sport "$port" 0xffff flowid 1:5
   done
   [ "$DRY" = 1 ] && return
   { echo "os=Linux"; echo "iface=$IFACE"; echo "ports=$PORTS"; echo "summary=$SUMMARY"; } >"$STATE"
}

linux_stop() {
   local iface="$IFACE"
   [ -f "$STATE" ] && iface="$(awk -F= '$1 == "iface" { print $2 }' "$STATE")"
   if [ "$DRY" = 1 ]; then echo "+ tc qdisc del dev $iface root"; return; fi
   # Only remove what this script put there
   if tc qdisc show dev "$iface" | grep -q "netem 40:"; then
      tc qdisc del dev "$iface" root 2>/dev/null || true
   fi
   rm -f "$STATE"
   [ "${1:-}" = quiet ] || echo "netsim: off"
}

# --------------------------------------------------------------- status

measure() { # port
   command -v curl >/dev/null || return 0
   local t
   t="$(curl -s -o /dev/null --max-time 5 -w '%{time_connect}' "http://127.0.0.1:$1/" 2>/dev/null || true)"
   case "$t" in
      "" | 0.000000) echo "  port $1: nothing listening" ;;
      *) awk -v t="$t" -v p="$1" 'BEGIN { printf "  port %s: TCP connect takes %.0f ms\n", p, t * 1000 }' ;;
   esac
}

status() {
   if [ -f "$STATE" ]; then
      echo "netsim: ON  $(awk -F= '$1 == "summary" { sub(/^summary=/, ""); print }' "$STATE")"
      PORTS="$(awk -F= '$1 == "ports" { print $2 }' "$STATE")"
   else
      echo "netsim: off"
   fi
   local port
   for port in ${PORTS//,/ }; do measure "$port"; done
}

SUMMARY="$PROFILE: ${RTT} ms round trip, ${DOWN} Mbit/s down, ${UP} Mbit/s up, ${LOSS}% loss, ports $PORTS on $IFACE"
case "$CMD" in
   start)
      need_root
      if [ "$OS" = Darwin ]; then mac_start; else linux_start; fi
      [ "$DRY" = 1 ] || { echo "netsim: ON  $SUMMARY"; echo "Turn it off with: $0 stop"; }
      ;;
   stop)
      need_root
      if [ "$OS" = Darwin ]; then mac_stop; else linux_stop; fi
      ;;
   status) status ;;
   -h | --help | help) usage ;;
   *) echo "netsim: unknown command: $CMD" >&2; echo >&2; usage 2 ;;
esac
