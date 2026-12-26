# Testing the local Home host

Run these checks from a prepared PsiDE directory with a matching live test-chain Wasm. The first command uses the test kit. The `live-funding` checks take a compiled release implementing the funding interface. The browser checks take a source folder. Replace the directories and account name with the ones you built.

```sh
node --test test/live-services.test.mjs test/chain.test.mjs
node test/live-funding.mjs /path/to/give-release
node test/live-funding.mjs /path/to/renamed-release oakfund
node test/native-home-browser.mjs /path/to/renamed-funding-source chromium
node test/native-home-browser.mjs /path/to/renamed-funding-source webkit
```

The integration test loads the release's service, query and client plugin. It checks the module hashes, a guest read, a declined payment, an approved payment with a mismatched recipient that rolls back, and a successful retry. It checks live events and a fresh PQL read against the same ledger. Give also runs the scripted service checks on separate ledgers.

The browser checks use Playwright Core and a renamed funding project with the `service-v1` profile, its standard controls and no scripted UI test. They import the source folder, compile it in the IDE, and exercise manual account changes, payments and reset.

## Interactive testing

Build a `service-v1` project to open it in local Home. Pick a test account or sign out above the preview. **Test UI** expands the interactive preview when the project has no test script. With `tests/home.json`, it asks for confirmation before resetting the local ledger and running the script. Use a `receipt` step for each action you need the chain to confirm. The script can also run from `clpsi pside test-ui`.

**App console** shows up to 60 recent messages from the current app frame. Each entry is untrusted text limited to 512 characters. The preview captures up to 40 entries per second, including errors and unhandled rejections. A restart or account switch clears the panel. Verify successful transactions using the host receipts and test balances.

## Interpreting results

- **Approvals** come from the owning plugin through Home. Verify the pending ID, user and request kind before sending a decision. A successful decision means the plugin accepted that answer. A transaction is confirmed only when the host emits a receipt. A decline or chain rejection leaves the block and balances unchanged.
- **Balances** in the controller snapshot are integer units of the test token. Divide by 10 raised to the reported precision for display. The app still needs Wallet's permission to read private balances.
- **Account switches** require an increasing session number. A switch keeps the ledger and discards pending requests, live streams, client tables and local grants.
- **Live query timing** follows the pinned Supervisor. Closing an answered service subscription in its first second can put the same query on hold. Waiting alone after that happens does not release it. A new action after the backoff allows another attempt. Give reopens its subscription on campaign creation. The integration test waits just over a second after the initial answer before creating a campaign so it can check the automatic refresh. The controller’s `query` action reads the service directly with `client-plugin/api/node.bin`, independently of the UI and the plugin’s own `pql` method. A live query instead uses `client-plugin/api/schema.bin`.
