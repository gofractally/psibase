# One transaction that two apps' plugins add to: when the host signs it

A design note. Nothing here is built. It proposes the rule that makes step 7 of
"Asking another app for something" (`.claude/skills/psibase-app/SKILL.md`) work
in a browser, and says what the rule rests on.

The owner's sentence it has to make true: "bridge asks supervisor to ask
token-client.wasm to transfer(...). token-client.wasm determines if it needs
permission ... or if it has already cached permission ... then
token-client.wasm adds the transfer action to the transaction being built ...
apps never see the whole transaction nor add actions from other apps; they
always use the other app's client plugin message."

`A` is the asking app (the page the user is on), `O` the owning app, `u` the
user.

## What happens today (head 7b19c0b514)

- **A plugin cannot name another service's action.** `tx_add` stamps every
  action with the adding plugin's own app (`broker.rs`, `stamp(&call.app, …)`),
  and only a plugin serving a request that descends from the opener's may add.
  So in every shared transaction, each action of service `O` was built by `O`'s
  plugin. That half of the owner's sentence is already enforced.
- **`tx_submit` always asks.** It hands on with `approved_before = false`;
  `must_confirm` is true when any action is not the opener's own; so
  `confirm = true`.
- **The browser refuses `confirm = true`** (`consent.ts`: "this needs your
  confirmation, which this client cannot ask for yet"). Its two signing
  branches need every non-fuel action to be the page's (OWN) or every one to be
  the vouching service's (STANDING). A transaction of `A`'s and `O`'s actions
  fits neither, permission or not.
- **The terminal asks** a question of its own over the whole transaction.
- **Every plugin that joins a transaction today was written for that
  question.** Eleven call sites in six plugins add to a caller's transaction;
  only the wallet's `request_payment` consults anything:

  | Plugin method | Adds | Consults |
  |---|---|---|
  | tokens `request_payment` | `transfer` | one-time record or standing permission, else `needs-user` |
  | tokens `refuel` | `transfer` to the user's own fuel | caller must be the resource app; the host pins the shape |
  | tokens `deposit_into` | `transfer` from the user's balance into the CALLER's custody, any token, any amount | nothing |
  | tokens `withdraw_from` | `transfer` from what the caller holds for the user to the user's balance | nothing |
  | tokens `accept_into` | `accept(token)` | nothing |
  | nft `accept` | `debit` | nothing ("a transaction the user then sees") |
  | nft `offer` | `credit` | `host::ask`, a host-drawn question, unless the caller issued the NFT |
  | symbol `buy_for`, `unassign`, `assign` | `buyFor`, `unassign`, `assign` | caller checks only |
  | sites `store`, `remove` | `storeSys`, `remove` | own path only |
  | virtual-server `top_up` | `refresh_res` | fuel |

  Bridge's and Exchange's plugins call `deposit_into`, `withdraw_from` and
  `accept_into` today.

## The proposal as given, and what is wrong with it

Proposed: the host signs a shared transaction when every action is the page's
app's own, or an action of a service added by that service's own plugin.

Because of the stamp, "added by its own service's plugin" is true of every
action of every shared transaction. The rule therefore reduces to "a shared
transaction is never asked about", and it turns on silently for all eleven call
sites above the moment it lands. The one that matters: any app the user has
entered could call `deposit_into` from its page and have any amount of any
token moved into its own custody, signed with no question. Today that is
stopped only by the browser refusing every crossing transaction.

The rule is right about who decides. What it lacks is the plugin SAYING that it
decided. "The plugin added it" and "the plugin consulted its rules and the user
allowed it" are different facts, and only the second is a reason to sign.

## The rule proposed here

**A plugin that adds an action to a transaction it joined says, in the same
call, that the user allowed it and how: `once` (a one-time approval it just
consumed) or `standing` (a standing permission it counted against). The broker
keeps that word with the action. A shared transaction is signed without a
question when every action that is not the page's app's own carries that word
from its own service's plugin. An action added without it is asked about, as
today.**

So nothing changes for a plugin that does not say it: the terminal asks, the
browser refuses. A plugin opts each call site in by writing the word, and a
call site that writes it is one a reviewer and a test can find.

### Plugin side

`SharedTransaction::add_allowed(method, data, how: Allowed)` beside `add`.
`Allowed` is `Once` or `Standing`. Only a joiner may use it (the opener's own
actions need no word); it is refused on a transaction the caller opened.

In the wallet, `request_payment` uses it at its two existing add sites: after
`erase_if` consumed the one-time record (`Once`), and after `put_if` counted the
standing permission (`Standing`). Nothing else in the wallet changes for the
rule to work.

### Broker

- `tx_add` takes the optional word and stores it per action.
- `tx_submit`: as today, `confirm` when the origin is not the opener's app.
  Otherwise, if every action whose service is not the opener's app carries the
  word, `confirm = false` and the host is told `joined`: the list of
  (service, how), the broker's word as `under` and `fuel` are. If any does not,
  `confirm = true` as today.
- A fuel prefix is counted apart, as now. `refuel` does not use the word.
- `submit_under` is unchanged.

### Host (`consent.ts`): a third branch, JOINED

`confirm` false, no `under`, `joined` not empty. Signed iff all of:

- every action's sender is `u`, and `A` is entered as `u` (as OWN);
- every non-fuel action's service is `A` or is named in `joined`; every name in
  `joined` has at least one action; none is `A`; none is on the DENYLIST (an
  account-control service's actions stay on its own page);
- each joined service is entered as `u` in this browser (the user decided on
  `O`'s page as `u`, so `O` has that session; this is the one fact the key
  store's side can check for itself);
- for `how = standing`: the host's own record `vouch[chain][u][O][A]` exists;
- not from the terminal page (`shell`), and no evidence (see below).

`confirm` with `joined`, or `under` with `joined`, is refused, not resolved.
CONFIRMED stays refused; the skill's "one-time approval the host will sign
under" is this branch, with no host-drawn page.

## Why it is safe, and what it rests on

1. `A` cannot build, change, reorder into, or remove `O`'s action. It sends
   `O`'s plugin a message; the bytes are `O`'s plugin's. (Existing broker
   tests; one added for the word.)
2. `A` cannot say the word for `O`. The word rides `tx_add`, which stamps the
   caller's own app; `joined` is made by the broker from those stamps.
3. An action of `O` signed by `u` gives `O`'s service `u`'s word and nothing
   else. A service calls other services as itself, so the action cannot be
   spent anywhere but `O`.
4. A one-time approval is consumed before the action is added and covers the
   recorded request exactly; that comparison is the wallet's, in its own table.
5. What the host verifies itself is narrow: the sender, the two sessions, the
   denylist, the fuel shape, the vouch record for `standing`, and that the bytes
   signed are the bytes checked. That `O`'s plugin said the word is the
   broker's word. So is `under` today.

**The risk, plainly.** For `once`, the host has seen nothing: `O`'s plugin's
word is the whole check. A method of `O`'s plugin that says `Once` without
having consulted, or a second method that lets another app mark a request
allowed, is a silent signature of `O`'s action from any page the user has
entered. For the wallet that means the user's funds. The rule is exactly as
good as each owning plugin's discipline at the call sites that write the word.
I read the owner's sentence as choosing that: the owning plugin decides. The
explicit word is what keeps that surface to named lines instead of every
joiner.

**An option if that is too thin:** a host record for `once` as well. `O`'s
plugin, on a call whose root is `O`'s own page, tells the host
`vouch_once(A)`; the host keeps one use for (chain, `u`, `O`, `A`) and spends
it when it signs. Then even a wallet bug cannot be driven from `A`'s page
alone: the user must have been on `O`'s page and `O`'s plugin must have spoken
there. It does not bind the amount (the host does not know the terms). It costs
one host call and one record. I would not build it first; it can be added to
the JOINED branch without changing the plugin API.

## The questions asked

**What `host::vouch` is still for.** A standing permission lets `O`'s plugin
act with no visit to `O`'s page at the time of use. The host's record is the
only evidence outside `O`'s plugin that the user ever gave one, from `O`'s own
page. Keep it, and require it for `how = standing` in JOINED as for
`submit_under`: the record already exists and is written by the same wallet
code at grant time, so this costs nothing new, and it keeps one rule for a
standing permission whichever path uses it. The alternative (the plugin's word
is enough for standing too) would make `vouch` useless everywhere but
`submit_under`, and two paths for one permission with different checks is the
thing to avoid. Decision needed: required (proposed), or dropped.

**A plugin that adds without consulting.** Under the rule here it is not
signed silently: it did not say the word, so it is asked about (terminal) or
refused (browser), exactly as today. So `deposit_into`, `withdraw_from` and
`accept_into` need not go for the rule to be safe, but in a browser they stay
unusable from another app's page, which is the fault the bridge hit. Proposed
for each:

- `deposit_into`: remove. A deposit into the caller's custody is a payment;
  the caller asks `request_payment` with its own escrow address as `to`. Bridge
  and Exchange change their one call each.
- `withdraw_from`: it cannot say `Standing` (there is no vouch) or `Once`
  (nothing is consumed). It moves tokens from what the CALLER holds for the
  user to the user's own balance, which takes nothing from the user. Either it is
  asked through `request_payment` too (the user approves receiving their own
  money: a wasted trip), or `Allowed` gets a third value `Harmless` that a
  plugin may say for an action that gives the user something and takes nothing,
  and the host signs it with no record. Decision needed. I lean to the third
  value, restricted in the wallet to exactly this shape and `accept`, because
  the other choice sends the user to the wallet to approve a withdrawal to
  themselves.
- `accept_into`: as `withdraw_from`.

The nft, symbol and sites joiners are untouched by this change and stay under
the question. nft `offer` draws its question with `host::ask`, which the skill
now rules out ("nobody but `O` asks about `O`'s actions"); that is a separate
fault to file, not part of this.

**Tests that pin each wallet method** are in the list below (W1 to W6).

**WebKit.** Standing permissions do not work on Safari because the supervisor
origin's IndexedDB is kept per top-level origin there
(gofractally/psibase#2376; `vouches.ts`, `tables.ts`, checked on Safari
26.3.1): the vouch record written under `O`'s page is not there under `A`'s.
This rule has the same problem one layer down, and it is not only the host's
record. The plugin's own tables are in that same store, so the one-time record
`O`'s plugin marked allowed under `O`'s approval page is not found by `O`'s
plugin running under `A`'s page: step 7 answers `needs-user` again, for ever.
It fails closed; nothing is signed wrongly. Under the home dock every app is a
frame of the one top-level page `home.<root>`, so there is one store and the
flow should work on Safari too; that needs a hand pass on Safari itself. For an
app on a host of its own, Safari stays broken until plugin tables have one home
for every app's page; this note does not solve that.

**clpsi.** The same rule: it lives in the broker, which the terminal shares, so
a transaction whose joined actions all carry the word is signed with no
question there too. The user already decided in `O`'s view, which the terminal
brought to the front (`host.present`). The terminal keeps its question for
`confirm = true`, which is where every joiner that does not say the word still
lands. The terminal has no vouch store and one user for every app, so its
driver checks only that the list is the broker's and names no denied service.

**Evidence.** Unchanged per piece (who attached it, that app's verifier list,
never a key verifier). Proposed for the first build: a JOINED transaction with
evidence is refused, as STANDING is. If the bridge needs relay's proof and the
wallet's transfer in one transaction, lifting that is a second decision; I see
no new exposure in it (a piece adds no action), but it has not been thought
through here.

## Tests

Broker (`rust/psibase_broker`, unit):

- B1 a joiner adds with `Once`: `confirm` false, `joined = [(tokens, once)]`, no `under`.
- B2 a joiner adds without the word: `confirm` true, no `joined` (today's behaviour, pinned).
- B3 one action with the word and one without: `confirm` true.
- B4 the word is the adder's own: `A`'s plugin saying it marks `A`'s action only; no service appears in `joined` whose plugin did not add.
- B5 the opener saying the word on its own transaction is refused.
- B6 another app's view started the chain: `confirm` true whatever the words.
- B7 a plugin the opener did not ask cannot add, with or without the word (existing test extended).
- B8 with evidence attached: refused.
- B9 a fuel prefix beside joined actions: counted as fuel, not in `joined`.
- B10 `joined` cannot be set by a plugin or a view.

Host (`consent.test.ts`, `host-submit.test.ts`):

- H1 bridge's page, bridge's action and tokens' transfer, `joined = [(tokens, once)]`: signed.
- H2 an action of a service not in `joined`: refused.
- H3 a name in `joined` with no action, the page's own name, a name that is not an app's, a DENYLIST service: each refused.
- H4 `joined` with `confirm` true, and with `under`: refused.
- H5 the joined service not entered as `u`, or entered as another account: refused, `not-signed-in`.
- H6 `standing` with no vouch record: refused; with it: signed.
- H7 from the terminal page: refused.
- H8 with evidence: refused.
- H9 what is sent differs from what was checked by one byte: refused (`whyNotSigned`).
- H10 the worker and the page's frame both pass `joined` through and both check.

Wallet (`packages/user/Tokens/client-plugin`):

- W1 `request_payment` with no record: `needs-user`, a record stored, nothing added.
- W2 the same request after an approval: added with `Once`, the record gone; asked a third time: `needs-user` again.
- W3 a different amount, token, destination, or asking app than was approved: not covered.
- W4 declined: `false` once, nothing added.
- W5 a standing permission within its limits: added with `Standing`, counted; beyond them: `needs-user`.
- W6 `deposit_into` is gone (unknown method); `withdraw_from` and `accept_into` are whatever is decided above, each with a test that no caller can make them move anything out of the user's balance.
- W7 a source test: the call sites of `add_allowed` in every client plugin are a pinned list (file and function). A new one fails until the list is changed on purpose.

Terminal (`rust/clpsi`, echo plugin): T1 joined with the word: no question; T2
without: the question, as now.

Browser, one chain, when building is approved: the flow end to end from an
asking page (needs-user, the wallet's approval page, back, one transaction with
both actions applied); declined; and a joiner without the word refused in the
browser's present words.

## Decisions needed before building

1. The explicit word (`add_allowed`) instead of "any action its own plugin added". Proposed: yes.
2. `standing` in JOINED requires the host's vouch record. Proposed: yes.
3. `once` on the plugin's word alone, or with a host record (`vouch_once`). Proposed: the plugin's word; the record later if wanted.
4. Each joined service must be entered as `u` in this browser. Proposed: yes.
5. `deposit_into` removed; `withdraw_from` and `accept_into` by a third value `Harmless`, or through `request_payment`.
6. Evidence beside a joined action: refused for now, or allowed.
