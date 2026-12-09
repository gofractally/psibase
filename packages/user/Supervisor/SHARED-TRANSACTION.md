# One transaction that two apps' plugins add to: when the host signs it

gofractally/psibase#2463. This is the rule that makes step 7 of "Asking another
app for something" (`.claude/skills/psibase-app/SKILL.md`) work in a browser,
what it rests on, and what is left open.

The owner's sentences it makes true: "bridge asks supervisor to ask
token-client.wasm to transfer(...). token-client.wasm determines if it needs
permission ... or if it has already cached permission ... then
token-client.wasm adds the transfer action to the transaction being built ...
apps never see the whole transaction nor add actions from other apps"; and
"once wallet approves adding the transfer, and bridge approves adding its
action, bridge tells supervisor to send; no other user interaction is
required."

`A` is the asking app (the page the user is on), `O` the owning app, `u` the
user.

## The rule

**A plugin that adds an action to a transaction it JOINED says, in the same
call, that the user allowed it and how. The broker keeps that word with the
action. A shared transaction is signed with no question from any host when the
view that started it is the opener's own app's and every action that is not
the opener's own carries that word from its own service's plugin. An action
added without the word is treated as before: the terminal asks, a browser
refuses.**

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
- `submit_under` and the fuel prefix are unchanged; fuel is not among `joined`.

### Browser host (`consent.ts`): the branch JOINED

`confirm` false, no `under`, `joined` not empty. Signed iff all of:

- every action's sender is `u`, and `A` is entered as `u`, as for OWN;
- every non-fuel action's service is `A` or a joined service; every joined
  service has an action, is an app's name, is not `A`, is named once, and is not
  on the DENYLIST (an account-control service's actions stay on its own page);
- every joined service is entered as `u` in this browser;
- for `standing`, the host's own record `vouch[chain][u][O][A]` exists;
- `how` is one this host knows;
- not from the terminal page.

`joined` with `confirm` or with `under` is refused, not resolved. CONFIRMED
stays refused and there is no host-drawn question: nobody but `O` asks about
`O`'s actions. The check is made three times, as before (the worker, the page's
frame, the key store's side), each on the packed bytes, and what is sent is
compared byte for byte with what was checked.

### Terminal (`clpsi`)

The same rule, because it lives in the broker: a transaction whose other apps'
actions all carry the word is signed with no question. The terminal's own
question stays for `confirm = true`, which is where every joiner that does not
say the word still lands. The terminal has one user for every app and keeps no
vouch record, so it checks nothing more.

**Not done: the transaction's id in a browser.** A plugin's `submit` is answered
`Applied { id, block }`. The terminal answers the id it computed from the
signed transaction it pushed (`rust/clpsi/src/driver.rs`). The browser host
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
service's session, the denylist, the fuel shape, the vouch record for
`standing`, each piece of evidence, and that the bytes signed are the bytes
checked. That `O`'s plugin said the word is the broker's word, as `under` and
`fuel` are.

**For `once`, the host has seen nothing. `O`'s plugin's word is the whole
reason the action is signed.** A line that says `Once` without having consulted
the user's approval, or a second method through which another app can mark a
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

**The stricter alternative, not built: `vouch_once`.** `O`'s plugin, on a call
whose root is `O`'s own page, tells the host that `u` approved one request of
`A`; the host keeps one use for (chain, `u`, `O`, `A`) and spends it when it
signs a `once`. Then a wallet bug cannot be driven from `A`'s page alone: the
user must have been on `O`'s page and `O`'s plugin must have spoken there. It
does not bind the amount, since the host does not know the terms. Cost: one
host call in `O`'s approve path, one record in the supervisor's store beside
the vouches, and it fails closed wherever that store is partitioned, as the
vouch does. It can be added to JOINED without changing the plugin API.

## Every plugin method that adds to another app's transaction (head 7b19c0b514)

The same test lists these. None says the word except the first, so none of the
rest is signed unasked.

| Plugin method | Adds | Consults |
|---|---|---|
| tokens `request_payment` | `transfer`, with the word | the one-time record, or a standing permission; else `needs-user` |
| tokens `refuel` | `transfer` to the user's own fuel | caller is the resource app; the host pins the shape it signs |
| tokens `deposit_into` | `transfer` from the user's balance into the CALLER's custody | nothing. To be removed by the wallet's builder; callers ask `request_payment` |
| tokens `withdraw_from` | `transfer` from what the caller holds for the user to the user's balance | nothing. Open: see below |
| tokens `accept_into` | `accept(token)` | nothing. Open: see below |
| nft `accept` | `debit` | nothing |
| nft `offer` | `credit` | a question the client draws (`host::ask`), unless the caller issued the NFT |
| symbol `buy_for`, `unassign` | `buyFor`, `unassign` | that the caller is a plugin |
| symbol `assign` | `assign` | its own rule on who may |
| sites `store`, `remove` | `storeSys`, `remove` | that the path is the caller's own |
| relay `prove_into` | evidence only, no action | that the message is for the caller |
| virtual-server `top_up` | `refresh_res` | fuel, in the broker's own transaction |

Bridge's and Exchange's plugins call `deposit_into` and `withdraw_from`;
Bridge's also calls `accept_into`. Until those callers move to
`request_payment`, their transactions are refused in a browser exactly as
before this change.

**Open, with the owner:** whether a movement INTO the user's own balance out of
what an app holds for them needs no question, and whether accepting a token is
asked once per token. If either is "no question", that is the third `Allowed`
value, said by the wallet at a named line with the rule written beside it.

**To bring to the pattern, not part of this change:** nft `offer` asks with
`host::ask`, a question the client draws about `O`'s action. The skill rules
that out; `O`'s own view asks.

## `host::vouch`, STANDING and CONFIRMED afterwards

- `vouch` stays. It is the only evidence outside `O`'s plugin that the user ever
  gave a standing permission, seen from `O`'s own page. It is required for
  `standing` in JOINED exactly as for `submit_under`, so a standing permission
  has one host check whichever path uses it.
- STANDING (`submit_under`) stays for a transaction that is `O`'s own alone,
  started from `A`'s page (the wallet's `pay`).
- CONFIRMED stays a refusal in the browser. What reaches it now: a shared
  transaction with an action nobody said the user allowed, one that another
  app's view started, and a plugin's own `submit` on another app's chain.

## Safari

Standing permissions do not work on Safari because the supervisor origin's
IndexedDB is kept per top-level origin there (gofractally/psibase#2376;
`vouches.ts`, `tables.ts`, checked on Safari 26.3.1): the vouch record written
under `O`'s page is not there under `A`'s. This rule has the same problem one
layer down, and without any host record: the plugin's own tables are in that
same store, so the approval `O`'s plugin recorded under `O`'s approval page is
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
  app's view started is asked about whatever was said; evidence and an allowed
  action share a transaction; fuel leads and is not among `joined`.
- Source, `rust/psibase_broker/tests/allowed_sites.rs`: the two lists above.
- Terminal, `rust/clpsi/src/driver.rs`: with the word, no question and on to
  signing (`once` and `standing`); the opener cannot say it; without it, the
  transaction waits for the user.
- Browser host, `consent.test.ts` (JOINED), `evidence.test.ts` (beside a joined
  action), `host-evidence.test.ts` (the worker passes the broker's `joined` on
  and refuses the same actions without it).
- Wallet, `packages/user/Tokens/client-plugin/tests/payment.rs`: every payment
  is added with the word and never plainly; `Once` after an approval,
  `Standing` under a permission; nothing is added before the user decided.
- Live, `packages/user/Supervisor/ui/e2e/client-host.mjs`, steps APPROVE: the
  shop asks, the user approves on the wallet's page, and back at the shop ONE
  transaction of the wallet's transfer and the shop's own action is applied.
