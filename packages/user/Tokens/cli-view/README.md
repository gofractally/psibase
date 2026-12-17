# tokens terminal view (`/cli/cli.wasm`)

The token wallet on a terminal, under `clpsi`. A view holds no logic: it
shows pages of what the client plugin (`../client-plugin`) holds, asks for
the next page when a list is scrolled, applies the plugin's events to the
page it shows (or asks for that page again), and turns keys into the
plugin's commands. It links only the plugin's interface
(`tokens-client-api`) and `psibase_client_plugin` with the feature `view`:
`ratatui`, with a back end that draws into a frame the client puts on the
screen.

What it cannot do, because the client does not let it: draw outside its
region, draw in the client's reserved colour, see a key while the client
asks the user a question, call any plugin but its own app's. It never asks
for a confirmation or a passphrase: the client does, before it signs.

| File | What |
|---|---|
| `src/lib.rs` | the state (the pages loaded, the selection, the form), keys and mouse, the plugin's events |
| `src/draw.rs` | drawing that state with ratatui; changes nothing |

Screens: `1` Balances (live: the user's tokens, each with its three
figures: yours, held for you, held by you), `Enter` a token's screen: ITS
BALANCES IN THREE GROUPS (YOURS; HELD FOR YOU, by trustee; HELD BY YOU FOR
OTHERS, by beneficiary), each a table of the other account, the name, the
amount and what the row's terms let the user do; `↑↓` step through the
rows, the row's actions are done by the keys the line below says, `i`
shows the token's facts, and after a form the token's screen comes back;
`2` Waiting (`a` accept, `d` decline, `c` take back), `3` Activity (paged
history), `4` Requests; `s` the send form; `:` a command line (`:send bob 5 alice.gold lunch`,
`:send bob 5 psi`, `:burn 1 #3`, `:accept mybank.usd-savings`, `:watch 3`,
`:token 3`, `:create gold 4 1000000`, `:q`: a token is written as what it is
called, `psi`, `alice.gold` or `alice.#3`, or as its number; a name is in
small letters, and capitals typed are read as small); `q` leaves.
The mouse selects a row, switches tabs, scrolls.

## Whose words

The plugin's. Rows, sentences, forms, refusals, receipts and the liveness
line are what `figures`, `groups`, `accounts`, `waiting_rows`, `activity`,
`form`, `place`, `home` and `liveness` answer; this view lays them out and gives them keys.
Its own: the key hints, the tables' headings, the command line (a
command's words are its form's fields, in the form's order; `open
<address>` reads an address of the wallet's), and the screens the plugin
does not answer display-ready yet (the issuer's and permissions' tables,
the approval of another app's request, a token's facts).

`tests/screen.rs` draws every case of
`../client-plugin/tests/view-cases.json` (of `groups`: also each row with
the selection on it, for its `says_when_open` and the keys of its
actions; of `rows`: the sub-accounts, the one list of accounts this view
still makes) and looks for every text of its
`says`, and of its `says_among_tokens` (every list here is of several
tokens, so the token's name stands beside each figure). The status line
shows the liveness's whole `text`, by this view's choice: what it is held
to is the label the line begins with.

What a link asks for (`open /invoice?…`, a permission request, a keeper's
link) is shown as the plugin's form says it, its `fixed` fields not typed
over: Enter does it, Esc does not, and the keys go only to a field that
is the user's (a deposit's amount). `open` of a page that is no form goes
to this view's screen for it (`/`, `/history`, `/settings`, `/issuer`,
`/token/<id>`); it has none for `/receive` and `/request` and says so.

## Build

```sh
cd packages/user
cargo build --release -p tokens-cli-view --target wasm32-unknown-unknown
# -> <target>/wasm32-unknown-unknown/release/tokens_cli_view.wasm, served as /cli/cli.wasm
```

It imports `psi.send`, `psi.log`, `psi.now_ms` and nothing else.

## Test

```sh
cd packages/user && cargo test -p tokens-cli-view --target "$(rustc -vV | sed -n 's/host: //p')"   # native: keys and events in, the frame's text out
clpsi --dev tokens=<dir> open tokens --headless --keys 'until:Yours dump'
rust/clpsi/tests/wallet_test.py                        # the screens against a real node
```

## Proxied and cancelled tokens

A token's details say whether it can be cancelled (or that it is
"cancelled, to be removed") and who runs it: "the network's own rules, for
good", or "its issuer's contract" with what the contract is asked about now
and may come to be. The Issuer tab's list marks a cancelled token the same
way. `:flag <token> <setting> on` takes `unrecallable`, `unfreezable`,
`uncancellable` and `open-to-all`, each given up for good (`off` is refused
by the plugin in words, and the Issuer tab's `f` key only gives up taking
back: on a token that has, it says so and asks nothing);
`approves-holders` alone is turned `on` and `off`. What an issuer records
for an account is `:holder allow|deny|forget <token> <account>`. A token's
facts (`i`) say its icon as the content id's text of the image in the
Files app, or `none`; a tag is shown as its decimal number, and as a name
only where it is a sub-account of the user's own that has one (the
plugin writes that name: the view never reads a number as a name). There is no screen here for setting what a token
proxies, for cancelling one or for removing a cancelled one: the wallet's
pages have them.

