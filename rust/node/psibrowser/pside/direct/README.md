# Direct installation in the local PsiDE editor

This is a development host overlay for the Mac profile kit. The standalone
[gofractally/pside](https://github.com/gofractally/pside/tree/e9ebf99907ea4d09a1d1ad226a42a1992e6f8d2c)
project owns the editor, source checks, fork history and release builder.
Home owns the private app grid. Files serves the deployed site and its
publication state. The App Store indexes apps that opt in. Anyone who can
access the network can still access an unlisted deployment by account.

## Stage a test tree

Use a separate, unsigned output directory on macOS. Supply these inputs.

1. The Resources directory from the Mac profile kit based on PsiDE
   `bd33776767573b82718f9f9a99feb1f19cfc4e8e`. It supplies the generated
   workbench, runtime, native SDK selector, identity code, TLS gateway and
   package cache. These inputs are outside the Psibase checkout.
2. The emitted site directory of PsiDE `e9ebf99907ea4d09a1d1ad226a42a1992e6f8d2c`.
3. An installed Psibase prefix with this revision's Rust node, CLI and
   indexed development packages. Rebuild the broker, Supervisor, CommonApi
   and Home together. Regenerate the package index after packaging.
4. A new directory outside all three inputs. Optional bundled starters are
   excluded so they cannot affect the test.

From the repository root run

```sh
direct=rust/node/psibrowser/pside/direct
bash "$direct/stage.sh" "$profile_resources" "$pside_site" "$next_prefix" "$out"
node --test rust/node/psibrowser/pside/host/{deploy,source}.test.mjs
```

The patch is specific to the generated desktop adapter in that profile.
When moving it into a new SDK, port its changes to the corresponding sources
and retain the standalone project's typed implementations. A mismatch applying
the patch means the desktop inputs have changed.

## Host contract

The local launcher supplies a private profile with the gateway TLS files
under `tls/`. It runs the staged `runtime/node host/main.mjs <profile>` with
a private stdin/stdout pipe. Keep stdin open for the session. Consume the
editor address and chain events privately. They contain the workspace
capability and a development credential. Never forward them to a project
or a log. The host starts the disposable Rust node in `Network-next/` over
a restricted Unix socket. The browser-facing network uses the gateway's
assigned port. A native shell must route the same origins and handle
`app:<account>` with Home's review flow. This staging step builds neither
the signed Mac launcher nor a hosted-network release.

The desktop editor checks the source URL against the current host status.
Only a canonical folder CID and bounded Files cursor can reach the private
socket. The editor checks file content and the full source fingerprint before
presenting a fork. Its first commit preserves the source. The second applies
the new account to the declared project components.

The host verifies the release and its stored code hashes, activates the
entry, site and schemas together and adds a listing only when requested.
An existing listing must be withdrawn before an unlisted update. Home
checks the account and requires an explicit Add. Opening the review link
does not install the app.

## Integration check

Use a fresh test chain and a disposable developer identity. Test with
[gofractally/devstore](https://github.com/gofractally/devstore/tree/e3b55e63a0723cd0e8653c2ccf521a44150bd590).

1. Deploy the catalog unlisted. Publish its source directory CID and fingerprint
   as a project. Sign into Home, add the account and copy the project's source link.
2. In the desktop editor choose **Fork from Files**. Verify that a stale origin
   is rejected, then review the current link, choose a fresh account and
   select **Build & run in Home** with the listing unchecked.
3. Use the returned Home review URL. Confirm Add, Open, Copy and Remove.
   The original should have one entry and the fork should be empty.
4. Publish the fork's own source under the new account. Check for the new
   project in two already open Home frames, without reloading. Confirm the
   original remains unchanged. Restart the development host and check that
   the new record survives the next unchanged build.
5. In a separate run choose the optional listing and verify the App Store
   version matches the active Files site CID.

WebKit isolates sibling localhost origins for Strict cookies. The browser
tests use the local-only CONNECT fixture for that engine. Chromium can
use the assigned localhost origin directly. Keep the cookie policy intact.
