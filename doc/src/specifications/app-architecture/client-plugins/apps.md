# App support

[Client plugins](../client-plugins.md) / [What is built](status.md)

## Wallet and payments

The web wallet's pages (`packages/user/Tokens/ui`) use the wallet's client plugin through
`clientPlugin()`.

- The tokens client plugin complete: the issuer's commands, an icon (stored through the Files app, `ipfs`), ownership (through
  nft's), deposits and withdrawals, standing permissions for other apps with payments under
  them, another app's read of balances; and its terminal view with a screen or a command for
  each. `psicl` shows a transaction that crosses apps with its arguments decoded by the
  services' schemas.

In the terminal (each covered by `wallet_test.py` and native
tests):

- tokens' `request_permission` and `balances_of_user` are redirects to the wallet's own view
  (the same mechanism as profiles: a persistent request table, `host.present`, `needs-user`,
  the broker delivering the caller's request once more). The wallet's view explains the limits
  and takes the decision; a request can be decided in another run of the program; a decision
  waits on record until the app that asked has heard it. Nothing of tokens uses `host.ask`.
- tokens' `request_payment` is the same redirect for a movement of the user's tokens into a
  transaction the ASKING app opened (`tx_open` / `tx_add` / `tx_submit`): approved once (the
  approval covers exactly the recorded request and is used up by the asker's retry) or with a
  standing permission scoped to (app, token, destination), the wallet's plugin adds its own
  `transfer` and the asker submits one transaction. The record is read by its id, which is
  128 random bits, by the wallet's own view only (`request(id)`; one refusal, `no-request`,
  for every id nothing is under). The wallet's plugin adds its `transfer` WITH ITS WORD that
  the user allowed it (`SharedTransaction::add_allowed`, `Once` or `Standing`:
  gofractally/psibase#2463), and both hosts then sign the asker's one transaction with no
  further question: `psicl` asks nothing after the wallet's screen, and the browser host
  signs it under its check's JOINED branch (each other app's service named by the broker with
  how its own plugin said the user allowed it, `once` or `standing`, on that plugin's word). An
  action another app's plugin adds WITHOUT that word is asked about in the terminal and
  refused in a browser, as before (an account-control service's action is the exception:
  a transaction asked about that holds one is refused in both): the wallet's `deposit_into`, `withdraw_from` and
  `accept_into`, and every joining method of nft and sites, are such today. The rule and
  what the host trusts are in
  `packages/user/Supervisor/SHARED-TRANSACTION.md`; `rust/psibase_broker/tests/allowed_sites.rs`
  holds the list of every such method and of the lines that say the word. See `packages/user/Tokens/client-plugin/README.md`.

- tokens' node queries are connections: `mine`,
  `heldByMe` and `ownedTokens`, with stored keys token-first;
  a view holds the first page of each list and knows how far it reaches. The client plugin's
  subscription is that first page, kept current by events; what is beyond it is read with
  `host.query` from the same connections. Two known shortcuts: a live view does not yet read
  past its first page (rows beyond it are a read at a block, asked again when a movement is
  taken, not folded with events), and `ownedTokens` still finds its rows by a bounded scan of
  nft, awaiting the decision on how tokens learns who owns a token.

- For other apps' plugins, tokens' client plugin also has `withdraw_from(tx, token, kind,
amount_units, memo)` (the mirror of `deposit_into`: out of what the CALLING app holds for
  the user, to the user's own balance; the custodian is never an argument) and
  `balance_of_user(token)` (one balance, under the same decision as `balances_of_user`).
  `sub_accounts_of(token, page)` lists one token's sub-accounts with the service's
  `mine(user, tokenId, trustee: user)`; a sub-account is looked up with `address(...)`.

- Sub-accounts in the wallet (the client plugin's `sub_accounts`, `create_sub_account`,
  `sub_deposit`, `sub_withdraw`, `sub_move`, `name_sub_account`, `set_offer`; the terminal
  wallet's screen 7): an amount set apart under a name is an escrow the user holds for
  themselves. With it every write action of tokens' service has a client method and a
  screen: the table is in `packages/user/Tokens/client-plugin/README.md`.

## Profiles, sites and assets

- Client plugins for nft, sites and profiles, each in `packages/user/<App>/client-plugin`
  (interface in `api/`), and a terminal view for profiles (`cli-view`).

- A decision about another app's data is shown by that app's own view: `host.present` /
  `host.dismiss`, the failure kind `needs-user`, the broker holding the caller's request and
  delivering the call once more. Built for profiles (the wallet asking for a display name).
  _Profiles asks once:_ its approval page is `/approve.html` (the
  question and two buttons, one press; `packages/user/Profiles/ui/approve.html`); both answers are
  kept by its plugin in persistent tables (`Permission`, `Declined`) and neither is asked for
  again; the calls an app makes together are ONE request, each joining the one presentation; a
  question the user put off ("Not now": the host ended the presentation undecided) is not raised
  again by the app's next calls, the request waits in Profiles and comes up by itself no sooner
  than a day later (`Raised`, `RAISE_AGAIN_MS`). The dock joins a `present` said again for the
  request it is showing.
  NOT DECIDED: whether reading what `profiles+1` answers anybody should need a permission at all.

## Dock

- **The dock is one bar (`packages/user/Home`, its README decisions 3, 4, 17 to 20).**
  The dock's bar is the only bar around an app: the network (a button that opens the list of the
  open apps, each with its close), which app is open, the account's name. It shows
  only what the dock and the supervisor know; an app has no way to put anything in it, and draws no
  header of its own in its frame (Forum is the example; `packages/user/Supervisor/DOCK-APPS.md`
  section 3). Everything the bar opens, the dock's notes and another app's approval page hang from
  under the bar. The account's fuel and its balance are NOT in the bar, nor in the account's panel,
  and the dock asks no app for them. What the dock does show that another app owns (the accounts
  the person may act as, which `roles` answers, are one) is read through the one supervisor from
  the app that owns it, on a channel the dock opens AS THAT APP'S VIEW, which the owner confirmed as
  the rule: a bundled app may act as a view of another app where the query permission is granted,
  because it only reports what the source app says; an app that is not bundled needs that grant.
  That rule needs no change to the supervisor. A change of the dock's account loads every app's
  frame anew at the same address. A transaction that goes out as the account PULSES THE ACCOUNT'S BUTTON for one
  second, and nothing else is drawn for it: every frame of the supervisor's that pushes a
  transaction under the dock says one word to the dock's page (`TRANSACTION_SENT`, with no app, no
  account and nothing of the transaction in it; `packages/user/Supervisor/ui/src/host/sent-word.ts`).
  It is a notice that a transaction was handed to the network, not a record of one (Home's README,
  "The rules it keeps"). NOT BUILT: the notifications bell (its data is undecided); favourites kept
  anywhere but on the device; Files, Contacts and Resources dropping their own header in a frame.

## Contacts

- **Contacts (gofractally/psibase#2436; not covered by
  `wallet_test.py`; in the default package sets DevDefault, ProdDefault and PrivDefault):** `packages/user/Contacts`: a client plugin
  whose state is NOT a mirror of the chain: the user's contacts are a persistent table kept
  by the host (this device, this user), never on chain; the list moves to another device as
  a text (`export_list` / `import_list`). Its service has no table and no action: it
  answers the one query the plugin needs (does an account exist), since a plugin queries
  only its own service. Another app gets one contact the user chooses in Contacts' own view
  (`pick`: `host.present`, `needs-user`, the choice kept in a persistent table until the
  app's call is delivered once more) or a name resolved (`resolve`, under a permission
  asked once, as profiles'). A terminal view. Tested against a played host and a played
  plugin only (`client-plugin/tests`, `cli-view/tests`): NOT yet run under `psicl` or the
  browser host against a node (`packages/user/Contacts/test/contacts_psicl_test.py` is
  written for that and has not been run). The page (`packages/user/Contacts/ui`, a view of the client plugin through
  `clientPlugin()`) is built, with `/approve.html` and `/welcome.html`; the layout mock is
  `packages/user/Contacts/ui/MOCK.md`. _Not built:_ a way for an app's page in a browser to send the
  user to Contacts for a `pick` and back (the general gap of `present` across apps'
  pages; see [consent](browser-status.md#consent)); carrying over the list the legacy Profiles plugin kept (that plugin
  is no longer in the tree, and a client plugin cannot read the legacy store).

## Forum

- **Forum's terminal view** (not yet run under `psicl` against a node). `packages/user/Forum/cli-view`, built as
  `/cli/cli.wasm` beside Forum's client plugin (`CLI_VIEW_APPS`). It calls only
  `forum-client-api`: the directory, the user's communities and invitations, a community's
  front page (for a members-only community seen from outside: its name, description, member
  count and how to join, and no topic is asked for), topics, a topic's posts, likes, members,
  a member, notifications, the review queue and the staff log, each a screen; and every
  command of the plugin from a command line (`:`; `help` lists them). Every list is read a
  page at a time with the cursor the plugin gave (`more`, `earlier`, `latest`); showing a
  topic calls `mark_read`, showing notifications `mark_seen`; the plugin's five events make
  the screen that can be about them ask again. What other people wrote is drawn through one
  function that turns control and text-reordering characters into `�`; an account's name is
  drawn by one function (`draw::account`), and inside a post's text only for the post's
  `mentions`. Tests: `cli-view/tests/screen.rs`, against a played plugin. _Not built:_
  drafts, a composer of more than one line (`\n` in the line stands for a new line), a
  community's hue as a colour, opening a topic AT a post (the plugin has no page "around
  post N", so a notification opens its topic from the top).
