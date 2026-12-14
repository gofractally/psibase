#!/usr/bin/env bash
set -euo pipefail

# Builds ./result for launch-nix.sh. Not incremental like build.sh: any change
# to a tracked file rebuilds everything. Extra arguments go to `nix build`.

SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )"
PROJECT_ROOT="$(dirname "$(dirname "$SCRIPT_DIR")")"

cd "$PROJECT_ROOT"
nix build .#psibase "$@"
echo "Built $PROJECT_ROOT/result" >&2
