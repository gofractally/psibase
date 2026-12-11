#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../../.."
: "${CARGO_PSIBASE:=cargo-psibase}"
: "${CARGO_TARGET_DIR:=$PWD/target}"
: "${PSIBASE_DATADIR:?Set PSIBASE_DATADIR to the matching SDK data directory (containing packages)}"
mkdir -p "$CARGO_TARGET_DIR"
CARGO_TARGET_DIR="$(cd "$CARGO_TARGET_DIR" && pwd)"
export CARGO_TARGET_DIR
export FAVOR_TEST_SERVICE="$CARGO_TARGET_DIR/wasm32-wasip1/release/favor.wasm"
export FAVOR_TEST_QUERY_SERVICE="$CARGO_TARGET_DIR/wasm32-wasip1/release/r-favor.wasm"
# invite_tests.rs: the invite service's pql door (Invite/query-service). Those tests also need
# the InviteService package of PSIBASE_DATADIR to be built from this tree (giftInvite).
export INVITE_TEST_PQL_SERVICE="$CARGO_TARGET_DIR/wasm32-wasip1/release/r-invite-pql.wasm"
# contract_tests.rs, rows_written_by_the_live_chains_code_are_read_by_this_code: set FAVOR_TEST_OLD_DIR to a
# directory holding an earlier build's favor.wasm and r-favor.wasm; without it that test prints SKIPPED.
python3 -m unittest discover -s packages/user/Favor/test -p test_rejections.py
"$CARGO_PSIBASE" psibase --manifest-path packages/user/Cargo.toml -p favor -p r-favor -p r-invite-pql build
"$CARGO_PSIBASE" psibase --manifest-path packages/user/Cargo.toml -p favor test "$@"
