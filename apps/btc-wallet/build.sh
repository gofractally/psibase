#!/bin/sh
# Builds the Bitcoin wallet and puts together the folder to deploy.
#
#   ./build.sh          build the page; the result is btc-wallet.app/
#   ./build.sh test     run the unit tests (no node needed)
#
# It needs Node.js 22 first on PATH (with corepack's yarn: the repository's
# pages are one yarn project, whose root is the repository's). The page uses
# the shared page library under packages/shared-ui, so unlike the tutorial
# app this directory cannot be copied out of the repository yet.
set -eu
cd "$(dirname "$0")"

need() { command -v "$1" > /dev/null 2>&1 || { echo "build.sh: '$1' was not found on PATH. $2" >&2; exit 1; }; }
need node "Install Node.js 22."
need yarn "Run 'corepack enable' (it comes with Node.js)."
case "$(node --version)" in v22.*) ;; *) echo "build.sh: Node.js 22 is needed; this is $(node --version)." >&2; exit 1 ;; esac

if [ "${1:-}" = test ]; then
    (cd site && yarn test)
    exit 0
fi

# 1. THE PAGE. The page library it shares with the other pages is built
#    first (it is skipped when nothing in it changed).
(cd ../../packages/user/CommonApi/common/packages/common-lib && yarn build)
(cd site && yarn build)
[ -f site/dist/index.html ] || { echo "build.sh: site/dist/index.html was not made" >&2; exit 1; }

# 2. THE FOLDER TO DEPLOY, in the layout of gofractally/psibase#2482. The
#    wallet is pages only: no server/, client/ or cli/.
rm -rf btc-wallet.app.new
mkdir -p btc-wallet.app.new
node tools/app-folder.mjs btc-wallet.app.new
rm -rf btc-wallet.app
mv btc-wallet.app.new btc-wallet.app

echo
echo "Built:"
(cd btc-wallet.app && find . -type f | sort | sed 's|^\./|  btc-wallet.app/|')
