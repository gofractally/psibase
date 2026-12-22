# The landing page's client side

`www` is the network's landing page: an app like any other. Its client plugin
(`/client/client-plugin.wasm`, this crate; the interface is `api/`) and its terminal
view (`../cli-view`, `/cli/cli.wasm`) are what `clpsi` opens when it is
started with no app, and what F1 comes back to.

| | |
|---|---|
| signed out | the network, its head block ticking (`host::subscribe_head`: no account, no service asked), "Sign in" and "Create an account", the apps there are |
| signed in | the user's apps as cards, each as its own client plugin describes itself (`card()`, the convention of `rust/psibase_client_plugin/src/card.rs`), asked again every 1.5 s while the page is looked at. Every app can be opened: ↑↓ and Enter, a press on its card, or its number (with more than nine apps, "1" waits a moment for a second digit, or Enter takes it). They are in the order of the one list (`rust/psibase_client_plugin/apps.txt`), then the apps it does not name by account name. The list scrolls with the selection; signing in as another account and signing out stay on the screen |

The plugin holds what the host and the other apps' plugins give it, and one
thing from its own service (`../service`): which of the network's apps are
installed (`apps`, gofractally/psibase#2438), for the page's apps section. The view asks the CLIENT, not the
plugin, for what is the client's: which apps it can open (`apps`), opening one
(`open`), signing in, out or as somebody else (`sign_in`, `sign_out`): a
view draws no sign-in; and the person's settings (`settings`, the key `t`):
the client's own screen, of which the view is told nothing.

Not here: the network's name and words from `branding` (that needs a client
plugin for branding; the page shows the node's host), and creating an account.

Build: `rust/clpsi/dev-build.sh` (both are `wasm32-unknown-unknown`: no chain
crate, no WASI). Tested by `rust/clpsi/tests/wallet_test.py` (phase C9).
