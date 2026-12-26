# Psibase AI for Mac

Psibase Home stays a web app. This small companion provides the Safari Web Extension that lets Home ask the on-device model for a reply. Apple's [distribution guide](https://developer.apple.com/documentation/safariservices/distributing-your-safari-web-extension) allows direct distribution of a signed and notarized Mac companion outside the Mac App Store.

## Connect a Mac

1. Use an Apple Intelligence-capable Mac with macOS 26 or later. Enable **System Settings → Apple Intelligence & Siri** and let the model finish downloading. Check [device and language availability](https://support.apple.com/en-us/121115).
2. In Home, open **AI → Apple Intelligence**. **Download for Mac** appears when the network includes a verified release. Unzip it, move **Psibase AI** to Applications and open it once. Keep the app installed.
3. Turn on **Psibase AI** in **Safari → Settings → Extensions**. Grant website access only to your trusted network’s Home and Supervisor domains. A [Safari web app in the Dock](https://support.apple.com/en-gb/guide/safari/ibrw4a0164a5/27.0/mac/27) has its own **Settings → Extensions**. Check that setting in the web app that will run Home.
4. Reload Home. Return to AI, select Apple Intelligence, choose **Check availability** and add the model. Share it with selected apps. Approve each use in Home as requested. The companion window and AI settings can both close.
5. To work offline, install Home and the apps you plan to use and load the needed projects before leaving the network. The model can answer offline. Services that submit transactions or depend on remote data still need a connection.

The extension targets Safari on macOS and its Dock web apps. Support for other browsers and iPhone or iPad Home Screen apps has not been established. If Safari or Gatekeeper refuses a download, obtain a verified release from the network operator.

## What crosses the boundary

The [content script](Extension/Resources/supervisor.js) runs only in eligible HTTPS pages and checks the Supervisor frame and parent Home origin. The extension background script checks the sender and model operation before invoking [Safari native messaging](https://developer.apple.com/documentation/safariservices/messaging-between-the-app-and-javascript-in-a-safari-web-extension). It forwards a status query or one bounded text request. The native handler ignores the Safari profile and never logs messages.

Both executables use the App Sandbox. Their only entitlement enables the sandbox. The extension has no server, listener, account keys, API credentials, app group or direct network permission. Each [Foundation Models](https://developer.apple.com/documentation/foundationmodels) request starts a fresh session without executable tools. The calling app receives the reply. Trust in the Home network, its Supervisor and the receiving app still matters. Site authorization and Home's app-level approval are separate controls.

## Build and test

Use Apple silicon, macOS 26 or later and Xcode 26. Run these commands from `packages/user/Ai/apple`. The scripts default to `/Applications/Xcode.app/Contents/Developer` and accept `DEVELOPER_DIR` for other Xcode installations. Each build uses a fresh output directory.

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
OUT="$(mktemp -d)"
./build.sh "$OUT/development"
./test/native-harness.sh "$OUT/test"
NATIVE="$OUT/test/NativeHarness.app/Contents/MacOS/NativeHarness"
"$NATIVE" --check
printf '%s' '{"action":"infer","input":{"model":"apple-on-device","messages":[{"role":"user","content":"Name one evergreen tree."}],"max_tokens":64}}' | "$NATIVE"
REQUIRE_APPLE_MODEL=1 node --test test/engine.test.mjs
```

The default build makes a local, ad hoc signed development app and ZIP. The download verifier rejects this build. The harness invokes the production handler with an `NSExtensionContext` test double and a real on-device session under the same sandbox entitlement. It tests malformed envelopes and availability on startup. This leaves Safari settings untouched. It cannot prove that a signed extension loads in a specific user's Safari profile.

### Run the WebKit integration test

The [WebKit fixture](test/webkit.test.mjs) loads the actual compiled `.appex` into a fresh, nonpersistent `WKWebExtensionController`. It binds an HTTPS server to IPv4 loopback and serves one Home page and a Supervisor iframe. WebKit injects the production scripts and supplies the sender metadata. Its native messaging delegate invokes the extension handler using a test context in place of Safari's interprocess handoff. The test verifies a real model response, rejects an unrelated parent origin and checks that denying site access blocks model calls.

Set `PSIBASE_TEST_CERT` and `PSIBASE_TEST_KEY` to the paths of an existing trusted test certificate and private key. Keep them outside the repository. The certificate must cover `home`, `supervisor` and `other` as subdomains of `PSIBASE_TEST_ROOT`, which defaults to `tix31.localhost`. Use a loopback test domain that resolves locally. The test leaves Safari profiles, extension settings and trust settings untouched.

```sh
export PSIBASE_TEST_APPEX="$OUT/development/Psibase AI.app/Contents/PlugIns/PsibaseAIExtension.appex"
REQUIRE_APPLE_MODEL=1 node --test test/webkit.test.mjs
```

Omit `PSIBASE_TEST_APPEX` to build a fresh extension in a temporary directory. Set `REQUIRE_APPLE_MODEL=1` to fail if the model or HTTPS fixture is unavailable.

## Publish a direct download

A release operator needs a **Developer ID Application** certificate in Keychain and a configured [notarytool Keychain profile](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution). Set `PSIBASE_APPLE_TEAM_ID` from the trusted publisher's Apple developer account, `PSIBASE_DEVELOPER_ID` to its full certificate name including the Team ID in parentheses, and `PSIBASE_NOTARY_PROFILE` to the profile name. Keep credentials outside the repository. The release command signs the nested extension and app with hardened runtime, submits only the signed app archive to Apple for notarization and staples the ticket before archiving it.

```sh
./build.sh "$OUT/signed" --release
ARCHIVE="$OUT/signed/Psibase-AI-macOS.zip"
./verify-release.sh "$ARCHIVE"
node ../assemble.mjs "$AI_CLIENT_WASM" "$OUT/ai-release" "$ARCHIVE"
```

The [verifier](verify-release.sh) checks the archive layout, identities of the app and extension, expected Team ID, sandbox-only entitlements, signatures, stapled ticket and Gatekeeper assessment. The assembler runs it again on the copy destined for the site. This step uses the same trusted Team ID environment variable. Omitting the archive leaves Apple setup guidance available without a download.

Before general release, confirm the signed app on a clean Mac with Safari and an installed Dock web app. Check site permission denial, extension disablement, model unavailability and a successful offline request from each intended app.
