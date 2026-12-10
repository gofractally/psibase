#!/bin/sh
# Builds every part of the app and puts together the folder to deploy.
#
#   ./build.sh          build everything; the result is todo.app/
#   ./build.sh test     run every test (no node needed)
#
# It needs, on PATH: cargo (with the targets wasm32-wasip1 and
# wasm32-unknown-unknown), node 22, npm, unzip, and psibase's own tools
# `cargo-psibase` and `psitest`. README.md, "Before you start", says how
# to get each. Two settings, both optional inside the psibase repository:
#
#   PSIBASE_SRC     a psibase checkout (the crates the app is built against)
#   PSIBASE_BUILD   its build tree (cargo-psibase and psitest are in there)
set -eu
cd "$(dirname "$0")"

# The build tree's tools, if a build tree was named.
if [ -n "${PSIBASE_BUILD:-}" ]; then
    PATH="$PSIBASE_BUILD/rust/release:$PSIBASE_BUILD:$PATH"
    export PATH
fi

need() { command -v "$1" > /dev/null 2>&1 || { echo "build.sh: '$1' was not found on PATH. $2" >&2; exit 1; }; }
need node "Install Node.js 22."
need cargo "Install Rust: https://rustup.rs"
need cargo-psibase "Set PSIBASE_BUILD to a psibase build tree (README.md, 'Before you start')."

# 1. THE ACCOUNT. app.json says which account the app runs as; this brings
#    the three lines that are compiled with it in step, and says where the
#    psibase crates are (.cargo/config.toml).
node tools/configure.mjs
account=$(node -e 'console.log(JSON.parse(require("fs").readFileSync("app.json","utf8")).account)')

if [ "${1:-}" = test ]; then
    need psitest "Set PSIBASE_BUILD to a psibase build tree."
    # The client plugin and the terminal view: plain Rust tests, run on
    # this computer.
    cargo test -p todo-client-plugin -p todo-cli
    # The site must be there before the package is put together.
    [ -d site/dist ] || "$0"
    # The service and the query service: on a simulated chain. (The tests
    # are in the service's crate: service/src/tests.rs.)
    cargo psibase test -p todo-service
    exit 0
fi

# 2. THE SITE. TypeScript to JavaScript, and the two plain files beside it.
[ -d site/node_modules ] || (cd site && npm install --no-audit --no-fund)
(cd site && npm run --silent build)

# 3. THE CLIENT PLUGIN AND THE TERMINAL VIEW. Two wasm files; they are
#    served from the site like its other files, so they go into site/dist.
#    (The plugin links the psibase crate, which needs the WASI target; the
#    view links nothing of the chain.)
cargo build --release --target wasm32-wasip1 -p todo-client-plugin
cargo build --release --target wasm32-unknown-unknown -p todo-cli
cp target/wasm32-wasip1/release/todo_client_plugin.wasm site/dist/client-plugin.wasm
# The terminal client asks for this name today. In the folder to deploy the
# same file is cli.wasm (step 5).
cp target/wasm32-unknown-unknown/release/todo_cli.wasm site/dist/cli.view.wasm

# 4. THE SERVICE AND THE QUERY SERVICE, and with them the package: one file
#    that holds both services, the site and what to do after installing.
#    It is how an app is installed until the deploy of step 5 exists.
cargo psibase package
package=target/wasm32-wasip1/release/packages/Todo.psi
[ -f "$package" ] || { echo "build.sh: $package was not made" >&2; exit 1; }

# 5. THE FOLDER TO DEPLOY (gofractally/psibase#2482): everything the
#    account will hold, under the names the deploy looks for.
rm -rf todo.app.new
mkdir -p todo.app.new/site
node tools/app-folder.mjs "$package" "$account" todo.app.new
rm -rf todo.app
mv todo.app.new todo.app

echo
echo "Built for the account '$account':"
(cd todo.app && find . -type f | sort | sed 's|^\./|  todo.app/|')
echo "  $package"
