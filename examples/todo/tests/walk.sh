#!/bin/bash
# The example's first-time walk, as tools/check-app runs it (its fourth
# check), on a chain with the app deployed: test/browser.mjs in Chromium.
# Two new people sign up at the network's landing page; the first adds,
# finishes and removes items on the app's own host and in the dock; the
# second finds none of them and is refused the first one's list by the
# chain. Every step prints "ok" or "FAIL".
#
# The test and the helper it imports (packages/user/Home/ui/e2e/lib.mjs)
# are copied side by side into the run's own directory, beside the logs.
set -uo pipefail
: "${REPO:?}" "${APP_DIR:?}" "${APP_ACCOUNT:?}" "${PORT:?}" "${LOGS:?}" "${WALK_MODULES:?}"
: "${PSIBASE_HOST:?}" "${NODE_EXTRA_CA_CERTS:?}" "${SHOTS:?}"
RUN=$(dirname "$LOGS")/walk
mkdir -p "$RUN" || exit 1
cp "$REPO/packages/user/Home/ui/e2e/lib.mjs" "$APP_DIR/test/browser.mjs" "$RUN/" || exit 1
cd "$RUN" || exit 1
APP=$APP_ACCOUNT PLAYWRIGHT_CORE=$WALK_MODULES exec node browser.mjs "$PORT"
