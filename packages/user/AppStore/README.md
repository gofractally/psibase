# App Store

This is the catalog that Home uses to discover apps on a Psibase network. Each listing identifies a published folder. The Developer tab lets you inspect a release, read its API documentation and open its exact source in PsiDE.

## Follow a request

1. [The React view](ui/src/main.tsx) opens the client plugin. [Typed queries](ui/src/queries) describe the data the page needs. The plugin publishes updated results when the catalog, reviews or signed-in account change.
2. [The client plugin](client-plugin/src/lib.rs) turns requests such as adding an app into actions for the active account. Its [live data model](client-plugin/src/live.rs) defines what the view can read.
3. [The service](service/src/lib.rs) checks the sender and records listings, reviews and account choices. [The query service](query-service/src/lib.rs) reads the catalog and serves listing assets.
4. A publisher stages a release in Files. The [approval page](approval/approve.js) asks the store plugin to identify the requesting app and the proposed release. A changed folder must be reviewed again.
5. [The Developer tab](ui/src/components/developer.tsx) opens the selected content ID in [PsiDE](https://github.com/gofractally/pside). That keeps a historical source review on the selected version when a newer version appears.

See [the store specification](STORE.md) for listing fields, publication and account permissions.

## Build and inspect

Open **gofractally/appstore** in PsiDE with **Open from GitHub**, choose **Open as new project**, then **Build**. Try searching the local catalog or reviewing a sample app. Preview data resets when you restart the sandbox. Choose **Verify** to check the published folder using a clean build.

For a terminal build, set `SDK` to a matching PsiSDK installation outside the checkout. Use Node.js 22.13 or later.

```sh
git clone https://github.com/gofractally/appstore.git
"$SDK/bin/clpsi" pside build appstore --clean --sdk "$SDK" --out appstore-release
"$SDK/bin/clpsi" pside verify appstore-release --sdk "$SDK" --report json
```

The build compiles the Rust service, query service and client plugin, derives their schemas, prepares the live queries, and bundles the React interface. The SDK pins external libraries. The source snapshot contains no application Wasm. Publishing to the network's designated `appstore` account requires that account's authorization.
