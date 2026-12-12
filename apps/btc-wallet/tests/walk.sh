#!/bin/sh
# The wallet's browser walk, as tools/check-app runs it (its fourth check):
# tests/browser.mjs against the chain check-app booted and deployed onto.
# The environment is check-app's (see its header). By hand: browser.mjs's
# own header says how.
set -eu
: "${PORT:?}" "${PSIBASE_HOST:?}" "${WALK_MODULES:?}" "${REPO:?}" "${APP_DIR:?}"
# The sign-in helpers and the walk, copied beside playwright-core.
cp "$REPO/packages/user/Supervisor/ui/e2e/signin-lib.mjs" "$WALK_MODULES/signin-lib.mjs"
cp "$APP_DIR/tests/browser.mjs" "$WALK_MODULES/btc-wallet-browser.mjs"
cd "$APP_DIR/site"
SIGNIN_LIB=$WALK_MODULES/signin-lib.mjs WALLET_MODULES=$APP_DIR/site \
    exec yarn node "$WALK_MODULES/btc-wallet-browser.mjs" "$PORT"
