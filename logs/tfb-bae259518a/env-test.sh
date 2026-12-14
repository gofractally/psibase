. $HOME/claude-linux-drift/env.sh
F=$B/rust-node-fixtures
export PSINODE_REQUIRE=1 PSINODE_CPP_BUILD=$B PSINODE_DIFFTEST_CORPUS=$F/corpus PSINODE_STORAGE_CPP_CAPTURE=$F/kept PSINODE_REPLAY_CAPTURE=$F/kept/out/single PSINODE_LOG_CAPTURE=$F/logs PSINODE_STATE_DUMP_WASM=$F/state-dump-target/wasm32-wasip1/release/state-dump.wasm PSINODE_VM_MODULES=$B PSINODE_ADMISSION_MODULES=$F/modules PSINODE_RS_TEST_ARTIFACTS=$F/rust-artifacts
CT="cargo test -r --locked --manifest-path $SRC/rust/node/Cargo.toml --target-dir $B/rust/rust-node-target -p psinode --features psinode/crash-points --test tls --test admin_start --test cli --no-fail-fast"
