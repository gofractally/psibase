# PsiDE for Mac

[Choosing a network](Networks.md) · [Assembling the desktop preview](ai/Packaging.md)

The opt-in `pside` binary runs in two configurations. Hosted starts a dedicated WebKit profile for one network. Local development starts the packaged workspace, node and local Home. The native picker runs before either configuration. The regular `psibrowser` target stays independent.

This directory contains the application shell and an overlay for the desktop distribution. The host modules replace their peers in the base app. The base app supplies the remaining workspace, SDK, node runtime, host modules and packages. Avoid running `host/main.mjs` directly from an incomplete overlay.

## GitHub

Choose **GitHub → Configure GitHub…** to open the GitHub app in Home on the selected network. The local chain queues the request while it starts. Hosted networks must provide the GitHub app. **GitHub → Open from GitHub…** on the development desktop opens the editor’s repository picker. Public repositories can be opened without configuring a credential.

## Local chain compatibility

This release uses native table 33 for the deployment index. The development host boots a fresh chain in `Network-v33`. It leaves the earlier `Network` directory and the project workspace in place. Previously installed development apps must be deployed again on the fresh chain. Hosted network trust records stay separate.

## Development

Use an Apple silicon Mac with the macOS 26 SDK and Swift 6.2. Apple Intelligence requires macOS 26 and an available system model. The application targets macOS 14 and can use local HTTP models independently. From `rust/node/psibrowser` run

```sh
cargo test --locked --features pside --bin pside
cargo build --release --locked --features pside --bin pside
node --test pside/host/deploy.test.mjs
node --test pside/ai/bridge.test.mjs
```

The WebKit test uses temporary fixtures and a mock HTTP provider. Set `PSIDE_TEST_APPLE=1` only when intentionally testing generation. The hosted policy test uses JavaScriptCore with a fake handler and exercises consent without inference.

```sh
swiftc -parse-as-library ../../../packages/user/Ai/apple/Engine.swift \
    pside/ai/{Loopback,ModelBridge,HostedModelTest}.swift -o "$TMPDIR/pside-hosted-test"
"$TMPDIR/pside-hosted-test"
```

The packaged development account has authority on its disposable node only. Hosted performs no automatic sign-in. A private loopback listener terminates the embedded WebKit connection and checks the selected deployment. Upstream requests use normal HTTPS validation. See [the verification guide](verified/README.md) for provisioning and isolated UI tests. Native model access in Hosted requires an explicit choice of network and a native grant per window. The Supervisor host and outside frame have different operations. The native handler checks the actual frame and top-level origins independently of caller-supplied service names.
