# Assemble the PsiDE AI preview for Mac

`package-preview.sh` combines a verified desktop build with the network picker, local model transport and desktop AI panel. Run on Apple silicon. It creates a fresh unsigned app, leaves the input app intact and never starts a node.

## Prepare the inputs

1. Keep the original desktop distribution made by the desktop workspace’s `pside/package-mac.sh` as `BASE`. Use the version with the GitHub starter, its matching Home and Vault, and the Supervisor public reply-port fix. The script uses its Node 22 runtime, SDK, identity helper, host modules and service packages.
2. Apply the native source overlay in a separate checkout of that desktop revision. Copy the updated `rust/node/psibrowser/{build.rs,src/bin/pside.rs,src/hosted_passkeys.rs,src/network.rs,pside/NetworkPicker.swift,pside/ai,pside/host}` and `packages/user/Ai/apple/Engine.swift` over their corresponding paths, preserving the rest of the checkout. Follow `pside/README.md` to build and test the `pside` executable with Swift 6.2 and the macOS 26 SDK. Supply this executable as `BIN`. Keep the matching `host/{main,deploy,starters,network,github-help}.mjs` beside the overlay.
3. When building on the desktop platform tree instead of this branch, apply its existing `Supervisor.patch` first, then `git apply --check Supervisor-native.patch` and `git apply Supervisor-native.patch` from the platform root using the desktop handoff patches. Skip the first patch if the reply-port fix is already present. Avoid copying a different checkout’s Supervisor sources over these patches. Supply the verified `Supervisor.psi` and its package index, either the full index or a single-entry JSON array. Preserve the base package’s metadata, CSP and Supervisor Wasm. The script checks these, the package hashes and the IPFS handle.
4. Use the prepared browser editor directory containing `typecheck.mjs`, emitted AI modules, `desk.css` and its SDK as `IDE`. Supply the matching AI app source containing `assemble.mjs` and its compiled client plugin. Supply the full browser PsiDE release directory with embedded source and a fresh locked verification report from that SDK.

## Match the node and the SDK

Use a desktop base built from the same protocol revision. Its editor must support the `homeTarget` IPC message and its host must pass the explicit network upgrade approval through to the installer. Build `psinode-rs` with the opt-in `local-test-site` feature. Only the reserved local site with Unix socket listeners is eligible. Stage release builds of `psibase` and `clpsi` and verify the boot package index against those packages. Use current Git and GitHub starter ZIPs with their clean verification reports.

`desktop-sdk.mjs` checks the five SDK locks against the prepared compiler files and stages them in `lib/PsiDE/sdk/current`. The previous SDK stays alongside it for desktop-only network extensions, unit projects and matching historical locks. The project supplies data, never the verifier. A failed verification does not trigger a fallback. Test the assembled app with

```sh
PSIDE_RESOURCES="$OUT/Contents/Resources" node --test \
  pside/ai/desktop-sdk.test.mjs pside/network-code.test.mjs pside/github-help.test.mjs
```

## Stage and sign separately

Run from `rust/node/psibrowser` with the named paths set. Use a new output path in an existing directory.

```sh
clpsi pside verify "$RELEASE" --sdk "$IDE" --report json > "$REPORT"
bash pside/ai/package-preview.sh "$BASE" "$BIN" "$SUPERVISOR" "$INDEX" \
  "$IDE" "$AI_SOURCE" "$AI_PLUGIN" "$RELEASE" "$REPORT" "$OUT"
```

`prepare-editor.mjs` compiles the editor link. `platform-pack.mjs` checks every released PsiDE output and derives the compact Local Home client with the verified plugin. It assembles AI and writes both fingerprints to `host/platform-pins.mjs`. Record the input revisions, release report, Supervisor hash and both fingerprints with the signing handoff.

Use the desktop signing process on the completed bundle, then run `codesign --verify --deep --strict "$OUT"`. Smoke-test with a fresh `PSIDE_DATA_DIR` so the private node boots the new package set. Hosted mode uses the selected network’s own Supervisor, AI and PsiDE releases. That network must serve the compatible bridge code, and the user must enable local model access in the network picker.
