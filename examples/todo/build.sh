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

# The tester `cargo psibase` runs: `psitest` of the build tree, or, where the
# tree was configured for the Rust tester (PSIBASE_TESTER=rust) and has no
# `psitest`, psitest-rs with the tree's data directory.
if [ -z "${CARGO_PSIBASE_PSITEST:-}" ] && ! command -v psitest > /dev/null 2>&1 && [ -n "${PSIBASE_BUILD:-}" ] && [ -x "$PSIBASE_BUILD/rust/rust-node-target/release/psitest-rs" ]; then
    CARGO_PSIBASE_PSITEST=$PSIBASE_BUILD/rust/rust-node-target/release/psitest-rs
    PSIBASE_DATADIR=${PSIBASE_DATADIR:-$PSIBASE_BUILD/share/psibase}
    export CARGO_PSIBASE_PSITEST PSIBASE_DATADIR
fi

need() { command -v "$1" > /dev/null 2>&1 || { echo "build.sh: '$1' was not found on PATH. $2" >&2; exit 1; }; }
need node "Install Node.js 22."
need cargo "Install Rust: https://rustup.rs"
need cargo-psibase "Set PSIBASE_BUILD to a psibase build tree (README.md, 'Before you start')."

# 1. THE ACCOUNT. psibase.json says which account the app runs as; this brings
#    the two lines that are compiled with it in step, and says where the
#    psibase crates are (.cargo/config.toml).
node tools/configure.mjs
account=$(node -e 'console.log(JSON.parse(require("fs").readFileSync("psibase.json","utf8")).account)')

if [ "${1:-}" = test ]; then
    [ -n "${CARGO_PSIBASE_PSITEST:-}" ] || need psitest "Set PSIBASE_BUILD to a psibase build tree."
    # The client plugin and the terminal view: plain Rust tests, run on
    # this computer.
    cargo test -p todo-client-plugin -p todo-cli
    # The service and the query service: on a simulated chain. (The tests
    # are in the service's crate: service/src/tests.rs.)
    cargo psibase test -p todo-service
    exit 0
fi

# 2. THE PAGE'S SCRIPT. TypeScript to JavaScript: ui/src/todo.ts becomes
#    ui/dist/todo.js. (The page and its style are plain files in site/,
#    carried as they are; step 5 puts the script beside them.)
[ -d ui/node_modules ] || (cd ui && npm install --no-audit --no-fund)
(cd ui && npm run --silent build)

# 3. THE CLIENT PLUGIN AND THE TERMINAL VIEW. Two wasm files; step 5 puts
#    them in the folder's client/ and cli/. (The plugin links the psibase
#    crate, which needs the WASI target; the view links nothing of the
#    chain.)
cargo build --release --target wasm32-wasip1 -p todo-client-plugin
cargo build --release --target wasm32-unknown-unknown -p todo-cli

# 4. THE SERVICE AND THE QUERY SERVICE. `cargo psibase package` compiles
#    both and puts them in one file, the package the tests install.
cargo psibase package
package=target/wasm32-wasip1/release/packages/Todo.psi
[ -f "$package" ] || { echo "build.sh: $package was not made" >&2; exit 1; }

# 5. THE FOLDER TO DEPLOY: everything the account will hold, laid out by
#    where each part runs (server/, client/, cli/, site/).
rm -rf todo.app.new
mkdir -p todo.app.new
node tools/app-folder.mjs "$package" "$account" todo.app.new
rm -rf todo.app
mv todo.app.new todo.app

echo
echo "Built for the account '$account':"
(cd todo.app && find . -type f | sort | sed 's|^\./|  todo.app/|')
