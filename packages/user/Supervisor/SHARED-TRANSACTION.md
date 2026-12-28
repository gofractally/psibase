# One transaction that two apps' plugins add to: when the host signs it

gofractally/psibase#2463. This is the rule that makes step 7 of "Asking another
app for something" (`.agents/skills/psibase-app/references/asking-another-app.md`) work in a browser,
what it rests on, and what is left open.

The owner's sentences it makes true: "bridge asks supervisor to ask
token-client.wasm to transfer(...). token-client.wasm determines if it needs
permission ... or if it has already cached permission ... then
token-client.wasm adds the transfer action to the transaction being built ...
apps never see the whole transaction nor add actions from other apps"; and
"once wallet approves adding the transfer, and bridge approves adding its
action, bridge tells supervisor to send; no other user interaction is
required."

**What the opener is handed afterwards.** Once the transaction is in a block,
the plugin that submitted it is handed, with the block, what ITS OWN actions
answered there (`Applied.answers`, `rust/psibase_client_plugin/src/host.rs`):
one entry for each action that plugin itself added, in the order it added
them, empty where an action returned nothing. Nothing of anybody else's is in
it: no entry for an action another app's plugin added, none for what the
broker or the host put in (the user's keys; in the terminal a fuel app's
actions too), and neither their number
nor their place, so the list is the same whatever stood between or around the
opener's actions. A plugin that only joined is told nothing, as before. Which
actions are the submitting plugin's own is the broker's record (`Submit.own`:
their places in the list it hands over) and is inferred by no host from an
action's service. It is every entry or none: the answers are read from the
node's reply for the execution in the block the receipt names, never the
trial's, and where that reply does not say what every action of the pushed
transaction answered, or the broker does not say which are the plugin's, the
plugin is handed none; never a part of the list and never a shifted one.
(Browser host: `ui/src/host/answers.ts`.)

`A` is the asking app (the page the user is on), `O` the owning app, `u` the
user.

## The rule

**A plugin that adds an action to a transaction it JOINED says, in the same
call, that the user allowed it and how. The broker keeps that word with the
action. A shared transaction is signed with no question from any host when the
view that started it is the opener's own app's and every action that is not
the opener's own carries that word from its own service's plugin. An action
added without the word is treated as before: the terminal asks, a browser
refuses. The exception is an account-control service's action: a transaction
that would be asked about and holds one is refused by the broker, for the
terminal as for a browser.**

Approval is something the owning plugin SAYS, at a named line. It is not
inferred from the plugin having added the action: the broker stamps every
action with the adding plugin's own app, so "added by its own service's plugin"
is true of every action of every shared transaction, and a rule built on that
alone would have signed every joining call site in the tree unasked.

### Plugin

`SharedTransaction::add_allowed(method, data, how)` beside `add`
(`rust/psibase_client_plugin/src/host.rs`). `how` is an `Allowed`:

- `Once`: a one-time approval the user gave in this plugin's own app's view for
  exactly this request, which the plugin has just used up.
- `Standing`: a standing permission the user gave this plugin's app for the
  asking app, which covers the request and against which it was just counted.

A third way ("the owning app's stated rule allows it without asking", with the
rule named in that app's source) is not decided and not built. The enum and the
wire leave room for it; every host refuses a value it does not know.

The opener cannot say the word (its own actions need none). The wallet says it
at the two add sites of `request_payment` and nowhere else.

### Broker (`rust/psibase_broker`)

- `tx_add_allowed(handle, actions, how)`: taken only from a plugin serving a
  request that descends from the opener's request for that transaction; refused
  from the opener, on the broker's own transaction (fuel), and for a `how` it
  does not know. The action is stamped with the caller's own app as every
  action is, so no plugin says the word for another's service.
- `tx_submit`: if the origin is the opener's app and every action whose service
  is not the opener's carries the word, `confirm` is false and the host is told
  `joined`: (service, how) for each such service, `standing` if any of its
  actions was allowed that way. One action without the word and nothing is
  said: `confirm` is true as before. Started by another app's view, it is asked
  about whatever was said.
- Where a transaction leaves (`hand_to_driver`), with `confirm` true: an action
  of an account-control service (`guarded`: the denylist, a service that names
  a front judged as its front) has the submitting plugin answered `an action of
  <service> is never signed on a confirmation: it is approved in a page of
  <its owning app>`, and no host is handed the transaction. Such an action is
  approved in a page of its owning app; a host's question is about the whole
  transaction and is not that approval. The rule reads the actions and not the
  word: the word of each action is not kept past `tx_submit`, so a transaction
  that holds an account-control service's action WITH the word beside another
  app's action without it is refused whole, and so is an account-control app's
  plugin's own `submit` made on another app's request.
- `submit_under` is unchanged. The fuel prefix (what the fuel app's plugins
  added to the broker's own transaction, put first and counted in `fuel`) holds
  no account-control service's action: where what they added holds one, none of
  it is put first, the log names the service, and the transaction goes on as
  after a top-up that failed. No plugin is refused for it. Fuel is not among
  `joined`.

### Browser host (`consent.ts`): the branch JOINED

`confirm` false, no `under`, `joined` not empty. Signed iff all of:

- every action's sender is `u`, and `A` is entered as `u`, as for OWN;
- every action's service is `A` or a joined service; every joined
  service has an action, is an app's name, is not `A`, is named once, and is not
  on the DENYLIST (an account-control service's actions stay on its own page);
- every joined service is entered as `u` in this browser;
- `how` is one this host knows (`once` or `standing`: both are `O`'s own
  plugin's word and are signed alike; the host keeps no record of a standing
  permission, see "STANDING and CONFIRMED afterwards");
- not from the terminal page.

`joined` with `confirm` or with `under` is refused, not resolved. CONFIRMED
stays refused and there is no host-drawn question: nobody but `O` asks about
`O`'s actions. The check is made three times, as before (the worker, the page's
frame, the key store's side), each on the packed bytes, and what is sent is
compared byte for byte with what was checked.

### Terminal (`psicl`)

The same rule, because it lives in the broker: a transaction whose other apps'
actions all carry the word is signed with no question. The terminal's own
question stays for `confirm = true`, which is where every joiner that does not
say the word still lands; a transaction that holds an account-control
service's action is not among them: the broker refuses it, the terminal is not
handed it, and its question is never about such an action, with a person
there, with nobody, or under `--yes`. The terminal has one user for every app,
so it checks nothing more.

**Not done: the transaction's id in a browser.** A plugin's `submit` is answered
`Applied { id, block, answers }`. The terminal answers the id it computed from the
signed transaction it pushed (`rust/psicl/src/driver.rs`). The browser host
answers an EMPTY id: the key store's side, which signs and pushes, hands back
the block and the floor and not the id. So a plugin that reports
"paid <transaction>" shows "paid " and nothing after it in a browser. The
transaction is applied all the same; a page that needs to name it has only the
block today.

### Evidence beside a joined action: allowed

A piece of evidence adds no action, is stamped with the app whose plugin
attached it, and is held to that app's own verifier list, never a key verifier.
A joined action is signed for its owner's word. Neither rule reads the other's
input. The one interaction looked for: a service whose action behaves
differently when a claim is present. Only that service's own package's plugin
can attach a claim for its verifier, so the claim that changes `O`'s action is
one `O`'s own side attached. No attack was found, so a JOINED transaction
carries evidence under the unchanged evidence rule; the bridge's receive can
hold relay's proof and the wallet's action together. A transaction that is to
be confirmed, or under `submit_under`, is still refused with evidence.

## What the host now trusts, and the risk

What the host verifies itself: the sender, the page's session and each joined
service's session, the denylist, each piece of evidence, and
that the bytes signed are the bytes checked. That `O`'s plugin said the word is
the broker's word, as `under` is.

**For `once` and for `standing`, the host has seen nothing. `O`'s plugin's word
is the whole reason the action is signed.** A line that says `Once` without
having consulted the user's approval, or `Standing` without a row of its own
that covers the request, or a second method through which another app can mark a
request approved, is a silent signature of `O`'s action from any page the user
has entered and where `O` is entered as the same user. For the wallet that is
the user's funds. The rule is exactly as good as each owning plugin's
discipline at the lines that say the word. That is the model chosen: the owning
plugin decides.

What bounds it:

- The lines are few and listed. `rust/psibase_broker/tests/allowed_sites.rs`
  holds every call of `add_allowed` in every client plugin (today: the wallet's
  helper and the two sites in `request_payment`) and fails when the tree and
  the list differ. Changing the list is the review.
- `A` cannot build, change or remove `O`'s action, and cannot say the word for
  it.
- An action of `O` signed by `u` gives `O`'s service `u`'s word and nothing
  else: a service calls other services as itself.
- The wallet uses up the approval (`erase_if`) or counts the permission
  (`put_if`) BEFORE it adds, so one approval is one action.

**No host-side record, by the owner's ruling.** A record in the supervisor's
store that `O`'s plugin spoke from `O`'s own page (for a standing permission,
or one use for a `once`) was the stricter design, and for standing permissions
it was built and then removed (16 December 2026): the Supervisor does not track
permissions; that is the client plugin's role, and though a plugin reads and
writes its saved state through the host, the decision is always the plugin's.

## Plugin methods that add to another app's transaction

The same test lists these, among every such method of the client plugins in
the tree. Neither says the word, so neither is signed unasked.

| Plugin method | Adds | Consults |
|---|---|---|
| sites `store`, `remove` | `storeSys`, `remove` | that the path is the caller's own |
| relay `prove_into` | evidence only, no action | that the message is for the caller |

## STANDING and CONFIRMED afterwards

- There is no `host::vouch`: a standing permission is a row of `O`'s plugin's
  own table and nothing else. `standing` in JOINED and `submit_under` are both
  signed on `O`'s plugin's word, with `O` entered as `u`.
- STANDING (`submit_under`) stays for a transaction that is `O`'s own alone,
  started from `A`'s page (the wallet's `pay`).
- CONFIRMED stays a refusal in the browser. What reaches it now: a shared
  transaction with an action nobody said the user allowed, one that another
  app's view started, and a plugin's own `submit` on another app's chain.

## Safari

Standing permissions do not work on Safari because the supervisor origin's
IndexedDB is kept per top-level origin there (gofractally/psibase#2376;
`tables.ts`, checked on Safari 26.3.1): the plugin's own tables are in that
store, so the approval or permission `O`'s plugin recorded under `O`'s page is
not found by `O`'s plugin running under `A`'s page, and step 7 answers
`needs-user` again. It fails closed; nothing is signed wrongly. Under the home
dock every app is a frame of the one top-level page `home.<root>`, so there is
one store for all of them. That is the reason the dock is the path that works
there; it is to be confirmed by a hand pass on Safari itself. An app on a host
of its own stays broken on Safari until plugin tables have one home for every
app's page.

## Tests

- Broker, `rust/psibase_broker/src/broker.rs`: a joined action with the word is
  not asked about and `joined` names its service; without the word, and with
  one of two, it is asked about; the word is the caller's own service's and is
  said by nobody for another; refused from the opener, from a plugin not asked,
  on the broker's own transaction, and in an unknown form; a chain another
  app's view started is asked about whatever was said; one that would be asked
  about and holds an account-control service's action is refused, and no host
  is handed it; evidence and an allowed
  action share a transaction; fuel leads and is not among `joined`.
- Source, `rust/psibase_broker/tests/allowed_sites.rs`: the two lists above.
- Terminal, `rust/psicl/src/driver.rs`: with the word, no question and on to
  signing (`once` and `standing`); the opener cannot say it; without it, the
  transaction waits for the user; one that holds an account-control service's
  action and would be asked about is refused, and nothing waits.
- Browser host, `consent.test.ts` (JOINED), `evidence.test.ts` (beside a joined
  action), `host-evidence.test.ts` (the worker passes the broker's `joined` on
  and refuses the same actions without it).
- Wallet, `packages/user/Tokens/client-plugin/tests/payment.rs`: every payment
  is added with the word and never plainly; `Once` after an approval,
  `Standing` under a permission; nothing is added before the user decided.
- Live, `packages/user/Supervisor/ui/e2e/client-host.mjs`, steps APPROVE: the
  shop asks, the user approves on the wallet's page, and back at the shop ONE
  transaction of the wallet's transfer and the shop's own action is applied.
