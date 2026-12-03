#!/bin/bash
# Builds what the demo needs from the demo branch (worktree ~/psibase-exchange-demo), niced, -j4, one step after another.
#   build.sh <steps>     status: ~/exchange-demo/logs/build.status, logs: ~/exchange-demo/logs/build-<step>.log
# Steps: wait js broker clientplugins cargopsibase ui modules pkg tokens2pkg clpsi
set -u
export CARGO_BUILD_JOBS=4 PATH="/opt/homebrew/opt/node@22/bin:$PATH" YARN_ENABLE_NETWORK=0
W=$HOME/psibase-exchange-demo; T=$HOME/psibase-exchange-demo-target; L=$HOME/exchange-demo/logs
U=$W/packages/user; X=$U/Exchange; XT=$T/exchange-client-plugin; CP=$T/rust/release/cargo-psibase
export CARGO_PSIBASE_PSITEST=$HOME/psibase-exchange-clp-tools/psitest
step() { name=$1; shift; echo "== $name $(date +%H:%M:%S) load $(uptime | sed 's/.*averages: //')" >> $L/build.status; ( "$@" ) > $L/build-$name.log 2>&1; echo "$name exit $? $(date +%H:%M:%S)" >> $L/build.status; }
for what in "$@"; do case $what in
 wait) n=0; while [ $n -lt 40 ] && pgrep -x -q 'rustc|ninja|cc1plus|clang' ; do sleep 15; n=$((n+1)); done; echo "waited $((n*15)) s for others' builds" >> $L/build.status;;
 js) step js bash -ec "
   cd $W/packages && nice -n 10 yarn install --immutable
   cd $U/CommonApi/common/packages/common-lib && nice -n 10 yarn build
   cd $U/Supervisor/ui && nice -n 10 yarn build
   cd $U/Tokens2/ui && nice -n 10 yarn build";;
 broker) step broker nice -n 10 cargo build -r -p psibase_broker --target wasm32-unknown-unknown --manifest-path $W/rust/Cargo.toml --target-dir $T/broker-size --config 'profile.release.opt-level="s"' --config profile.release.lto=true --config profile.release.strip=true --config profile.release.codegen-units=1;;
 clientplugins) step clientplugins bash -ec "
   nice -n 10 cargo build -r --target wasm32-wasip1 --manifest-path $U/Cargo.toml --target-dir $T -p tokens2-client-plugin -p symbol-client-plugin -p nft-client-plugin -p sites-client-plugin -p profiles-client-plugin
   for pair in Tokens2:tokens2 Symbol:symbol Nft:nft Sites:sites Profiles:profiles; do d=\${pair%%:*}; c=\${pair##*:}; mkdir -p $U/\$d/client-plugin/dist; cp $T/wasm32-wasip1/release/\${c}_client_plugin.wasm $U/\$d/client-plugin/dist/client-plugin.wasm; done";;
 cargopsibase) step cargopsibase nice -n 10 cargo build -r --bin cargo-psibase --manifest-path $W/rust/Cargo.toml --target-dir $T/rust;;
 ui) step ui node $X/ui/build.mjs;;
 modules) step modules bash -ec "
   nice -n 10 cargo build -r --target wasm32-unknown-unknown --manifest-path $X/client-plugin/Cargo.toml --target-dir $XT
   nice -n 10 cargo build -r --target wasm32-unknown-unknown --manifest-path $X/cli-view/Cargo.toml --target-dir $XT
   mkdir -p $X/client-plugin/dist
   cp $XT/wasm32-unknown-unknown/release/exchange_client_plugin.wasm $X/client-plugin/dist/client-plugin.wasm
   cp $XT/wasm32-unknown-unknown/release/exchange_cli_view.wasm $X/client-plugin/dist/cli.view.wasm
   ls -l $X/client-plugin/dist";;
 pkg) step pkg nice -n 10 $CP package --manifest-path $X/Cargo.toml --target-dir $T;;
 tokens2pkg) step tokens2pkg nice -n 10 $CP package --manifest-path $U/Tokens2/Cargo.toml --target-dir $T;;
 # The terminal's landing page (Www's client plugin and view) and the terminal views of the wallet, Symbols and Profiles:
 # head builds them for clpsi (rust/clpsi/dev-build.sh) but no package of head carries them.
 views) step views bash -ec "
   cd $U && CARGO_TARGET_DIR=$T nice -n 10 cargo build --release -p www-client-plugin --target wasm32-unknown-unknown
   cd $U && CARGO_TARGET_DIR=$T nice -n 10 cargo build --release -p tokens2-cli-view -p symbol-cli-view -p profiles-cli-view -p www-cli-view --target wasm32-unknown-unknown
   O=$HOME/exchange-demo/build-out/terminal; mkdir -p \$O/www \$O/tokens2 \$O/symbol \$O/profiles
   R=$T/wasm32-unknown-unknown/release
   cp \$R/www_client_plugin.wasm \$O/www/client-plugin.wasm; cp \$R/www_cli_view.wasm \$O/www/cli.view.wasm
   cp \$R/tokens2_cli_view.wasm \$O/tokens2/cli.view.wasm; cp \$R/symbol_cli_view.wasm \$O/symbol/cli.view.wasm; cp \$R/profiles_cli_view.wasm \$O/profiles/cli.view.wasm
   ls -l \$O/*";;
 clpsi) step clpsi bash -ec "cd $W/rust && CARGO_TARGET_DIR=$T/rust nice -n 10 cargo build --release -p clpsi && CARGO_TARGET_DIR=$T/rust nice -n 10 cargo build --release -p psibase_vault -p psibase_broker --target wasm32-unknown-unknown && cp $T/rust/wasm32-unknown-unknown/release/psibase_vault.wasm $T/rust/release/vault.wasm && ls -l $T/rust/release/clpsi $T/rust/release/vault.wasm";;
esac; done
echo "done $(date +%H:%M:%S)" >> $L/build.status
