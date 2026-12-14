#!/usr/bin/env -S direnv exec . bash
set -euo pipefail

SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )"
PROJECT_ROOT="$(dirname "$(dirname "$SCRIPT_DIR")")"

usage() {
    cat <<EOF
Usage: $0 [port] [producer] [host_ip]

Launch a fresh psinode chain from the Nix build in \$PROJECT_ROOT/result.
Deletes the existing db at \$PROJECT_ROOT/db before starting.
The node and the printed boot command both run from the Nix store path that
result pointed to when this script started, so a later rebuild does not change
them.

Arguments:
  port       Port to listen on (default: 8080)
  producer   Producer name (default: myprod)
  host_ip    Admin IP for PSIBASE_ADMIN_IP (default: \$HOST_IP env var)

Options:
  -h, --help  Show this help and exit
EOF
}

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
    usage
    exit 0
fi

PORT="${1:-8080}"
PRODUCER="${2:-myprod}"
HOST_IP="${3:-${HOST_IP:-}}"

if [ -z "$HOST_IP" ]; then
    echo "Error: HOST_IP not set"
    usage
    exit 1
fi

if [ ! -x "$PROJECT_ROOT/result/bin/psinode" ]; then
    echo "Error: $PROJECT_ROOT/result not found; run build-nix.sh first"
    exit 1
fi

# Resolve result once, so a rebuild can't change the node or the boot command
# mid-run. psibase finds its packages relative to its own path.
RELEASE="$(readlink -f "$PROJECT_ROOT/result")"
if [[ "$PORT" =~ ^[0-9]+$ ]]; then
    echo "Once psinode is listening, boot with: $RELEASE/bin/psibase boot -a http://psibase.localhost:$PORT/ -p $PRODUCER" >&2
else
    echo "Once psinode is listening, boot with: $RELEASE/bin/psibase boot -a <node-url> -p $PRODUCER" >&2
fi

DB="$PROJECT_ROOT/db"
rm -rf "$DB"
PSIBASE_ADMIN_IP=$HOST_IP exec "$RELEASE/bin/psinode" "$DB" -p "$PRODUCER" -l "$PORT"
