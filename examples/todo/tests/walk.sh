#!/bin/bash
# The example's first-time walk, as tools/check-app runs it (its fourth
# check), on a chain with the app deployed: test/browser.mjs in Chromium.
# Two people, each an account made with the psibase command and a public
# key over the node's socket, sign in with their key files; the first adds,
# finishes and removes items on the app's own host and in the dock; the
# second finds none of them and is refused the first one's list by the
# chain. Every step prints "ok" or "FAIL".
#
# The test and the helpers it imports (test/key-file.mjs, and
# packages/user/Home/ui/e2e/lib.mjs) are copied side by side into the run's
# own directory, beside the logs; the key files are written there too.
set -uo pipefail
: "${REPO:?}" "${APP_DIR:?}" "${APP_ACCOUNT:?}" "${PORT:?}" "${LOGS:?}" "${WALK_MODULES:?}"
: "${PSIBASE_HOST:?}" "${NODE_EXTRA_CA_CERTS:?}" "${SHOTS:?}" "${BUILD:?}" "${CHAIN:?}"
RUN=$(dirname "$LOGS")/walk
mkdir -p "$RUN" || exit 1
cp "$REPO/packages/user/Home/ui/e2e/lib.mjs" "$APP_DIR/test/browser.mjs" "$APP_DIR/test/key-file.mjs" "$RUN/" || exit 1
cd "$RUN" || exit 1
APP=$APP_ACCOUNT PLAYWRIGHT_CORE=$WALK_MODULES PSIBASE=$BUILD/rust/release/psibase CHAIN_DIR=$CHAIN exec node browser.mjs "$PORT"
