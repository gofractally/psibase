# What another app may ask the wallet to do, and who decides

A DESIGN NOTE, not built. The owner has decided its two questions
(sections 2 and 3, 2026-12-08); the build waits for the host's rule for
shared transactions (see "Order of building"). It follows `.claude/skills/psibase-app/SKILL.md`, "Asking
another app for something" (the seven steps; "Nobody but O asks about
O's actions"; the rules for whoever builds either side), and
`APP-READ-GRANT.md` beside this file for the read grant, which already
works this way.

The wallet is `O`: it owns the user's balances and the rules about them.
The asking app is `A` (the bridge, an exchange).

## What exists today

| What an app asks | The wallet's call | Does the wallet decide? |
|---|---|---|
| To read balances and acceptances | `request_read`, then the reads | Yes: a record by id, `needs-user`, `approve.html`, a grant kept per (user, app), taken back in Settings |
| A payment from the user's balance to any address, in the app's transaction | `request_payment(tx, token, amount, from, to, memo, standing, back)` | Yes: a one-time approval of exactly that request, or a standing permission for (app, token, destination); else a record and `needs-user` |
| A payment to the app's own balance under a standing permission | `request_permission`, `pay` | Yes |
| A deposit into what the app holds for the user, or a withdrawal out of it | `request_payment` with that holding as `to` or as `from` | Yes: the same request, record and approval as any payment |
| Several payments at once (making a market pays in two tokens) | `request_payments(tx, payments, back)`: 1 to 8 lines, each a `request_payment` without `standing` | Yes, ONCE for the whole list: one record, one id, one approval that adds every line's transfer in the order given, or one decline. Standing permissions answer only if they cover every line. Never a part of a list |
| Accepting a token | `accept_into(tx, token, back)` | Yes: a request of kind `accept`, decided once on the wallet's page |

(Until 9 December 2026 two more calls added a deposit and a withdrawal to
an app's transaction with nobody asked. Both are removed: no plugin in
the tree called them any more. What follows is the proposal that led
there, kept as the record of why.)

## Proposal

### 1. The unasked deposit goes (done)

A deposit into what an app holds for the user IS a payment from the
user's balance to an address, which `request_payment` already asks
about, records, and decides. Two calls for one thing is how the wrong
one got used.

- Remove the unasked deposit from the wallet's interface.
- The exchange's plugin calls
  `request_payment` with `to = {<the app>, <user>, <kind>}` and passes
  `needs-user` up to its view. (Its builder's change, or mine on
  word; a few lines and its tests.)
- `request_payment` keeps one rule the unasked deposit had and it lacks:
  where `to.trustee` is the asking app, `to.kind` is 16 or more (an
  app's escrow has a type of its own).

### 2. A movement toward the user: THE WALLET ASKS (decided)

The unasked withdrawal moved tokens out of what the asking app holds for this
user into the user's own balance. The first draft of this note proposed
that nobody be asked, since nothing leaves the user. THE OWNER DECIDED
OTHERWISE: "yes question needed.. the app isn't just holding your
funds, it may take them at will; thus only trusted apps are allowed to
transfer without asking every time."

So a movement out of what an app holds for the user goes through the
request flow like any payment:

- The withdrawal as a call that adds its action unasked GOES, as the
  deposit does. The asking app calls `request_payment` with
  `from = {<the asking app>, <user>, kind >= 16}` and `to` the user's
  own balance.
- The wallet's rule for that source: `from.trustee` must be the asking
  app (the broker's stamp) and `from.beneficiary` the signed-in user;
  `to` must be the user's own balance. Anything else from an app's
  holding is refused: an app may ask to bring the user's tokens home,
  not to move them between its accounts or to somebody else.
- With no permission: a record, `needs-user`, and the wallet's approval
  page asks in the wallet's words: "Take <amount> <token> out of your
  account at @bridge into your balance?" The decision is one-time,
  consumed by exactly that request.
- **A trusted app does not ask each time: a standing permission for
  this direction.** Today a standing permission is refused for any
  source but the user's balance. It gains a second kind:

  | | Outward (exists) | Homeward (new) |
  |---|---|---|
  | Scope | asking app, token, destination | asking app, token; the source is that app's holding for the user (kind 16 or more, any tag), the destination the user's balance |
  | Per transaction | `each` | `each` |
  | Per period | `total` in any `days` days | the same |
  | End date | `until` (to build) | `until` |
  | Kept as | `StandingTo` (app, token, destination) | a row of its own keyed (app, token), so that one never answers for the other |

  The limits bound what the app may bring home unasked, which protects
  the person from an app choosing WHEN their tokens leave its custody
  (and whatever follows from that in the app's own rules), not from
  loss: the tokens arrive in their own balance.
- It is offered on the approval page only with the rest of section 4
  (the user's own limits, the end date, the Settings card).

### 3. Accepting a token: THE WALLET ASKS, ONCE PER TOKEN (decided)

The owner: "yes".

`accept_into` makes the user a holder of a token they did not hold. It
changes what can be sent to them from then on, and a token's name is
its issuer's claim.

The wallet asks, once per token, through the same request flow: a request of kind `accept` (who asks, as stamped; the
token, with its issuer, what it is called and whether the issuer can freeze or
take it back, read by the wallet itself), `needs-user`, `approve.html`
shows "Hold <token> in your balance? @bridge asks, to give you what
arrived for you.", the decision is the acceptance itself (kept on
chain by the token service, so there is nothing to cache and nothing
to take back but the acceptance, which Settings already shows).

- A token the user already accepted: `accept_into` adds nothing and
  answers yes. Nobody is asked.
- A token the user REJECTED: refused in the wallet's words; the app is
  not allowed to ask again in a loop.
- The call keeps its name and gains the `needs-user` answer and a
  `back` path, as `request_payment` has.

### 4. The standing permission on the approval page

The plugin has standing permissions (`decide_standing`, `StandingTo`);
the approval page has them switched off
(`STANDING_FROM_THIS_PAGE = false`). Against the skill's sentence ("a
standing permission is scoped (asking app, kind of action, token,
destination) and bounded (per transaction and in total or per period,
with an end date), is the user's choice on O's screen whatever A asked
for, and can be seen and taken back in O's settings"):

| The skill asks | Today | To build before switching it on |
|---|---|---|
| Scoped: asking app, token, destination | Enforced | The page's sentence names the destination ("to your account at @bridge") |
| Scoped: kind of action | Not a field: always "from my balance to this address" | Two kinds (section 2): outward, and homeward from the asking app's holding; each said in its own sentence |
| Per transaction | `each` | |
| In total or per period | `total` in any `days` days (rolling) | |
| An end date | **None.** A permission lasts until taken back | A field `until` (a date; the page proposes 90 days, the user changes it; required), checked where `each` and `total` are |
| The user's choice whatever A asked | The page can only give the app's proposal as proposed | Three fields the user edits (each, in any N days, until), filled with the proposal; the plugin already takes them |
| Seen and taken back in O's settings | Terminal wallet only. **The browser wallet shows no payment permission** | A Settings card "Apps that may move your tokens": app, token, destination, limits, used so far, until; "Take back" (`revoke_payment`) |
| The host signs under it | Only a transaction made entirely of the wallet's actions; not on WebKit | The host's builder's part (its note) |

Until every row is built the switch stays off and the page says, as it
does, "That is not given here: you approve this one payment."

### 4a. One question for several payments, and the acceptance in the same yes (built, gofractally/psibase#2744 section 4.2)

- `request_payments(tx, payments, back)`: a list of at most 8 payments is
  ONE request. Each line obeys every rule of `request_payment` (section 2
  included: out of what an app holds for the user only that app asks, and
  only into the user's own balance). Refused whole before anything is
  recorded: no line, more than 8, the same token, source and destination
  twice, any line `request_payment` would refuse (`payment <k>: ...`).
- All or nothing. An approval is of exactly the list (equal lines in
  equal order) and adds every transfer in one call to the host; standing
  permissions answer for the list only if they cover every line, and are
  then each counted as a single request would count; otherwise the whole
  list is asked about. A list asks for no standing permission and none is
  given on one.
- A line (of a list, or the one line of `request_payment`) into the user's
  own balance of a token the user has NOT accepted says so on the request
  (`accepts`), and the one approval adds the user's `accept` before that
  token's first transfer. Section 3's rule holds: nothing is accepted that
  the user was not shown, and never under a standing permission. This is
  what "Withdraw a pool share never accepted, Approve, the account has not
  accepted this token" needed.
- A line the user cannot cover is marked on the request (`short`), and an
  approval of such a request is refused by the plugin in words.
- A request's record is ONE shape: `Requested.payments`, one line for
  `request_payment`. The kept table is `Asking`.

### 5. What does not change

- `request_payment`'s record, its id, its expiry (15 minutes), the 8
  waiting per app, the one-time approval consumed by exactly the
  request it names.
- Who asks is the broker's stamp. Nothing here reads an app's name
  from an argument or an address.
- The read grant.

## Order of building

AFTER the host's rule for shared transactions lands (an action added
to a shared transaction with an explicit approval, once or standing:
`SharedTransaction::add_allowed`, being built by the host's builder).
`request_payment`'s two places that add an action switch to it; an
action added with plain `add` behaves as today.

1. `request_payment` takes a source in the asking app's holding for
   the user (section 2), one-time approval only; the approval page's
   sentence for it; tests (another app's holding, another user's, a
   destination that is not the user's balance: each refused).
2. `accept_into` as a request of kind `accept` (section 3): the
   record, the page's screen, tests.
3. The unasked deposit and withdrawal removed (done); `request_payment` gains
   the kind rule; the exchange's and the bridge's
   plugins moved over with their tests.
4. The end date, the user's own limits on the approval page, the
   homeward standing permission, the Settings card; then the switch.

Each step leaves the wallet's native suite, its page's unit suite and
`rs-test-Tokens` green.

## Also noted for the wallet

- A person who signed up on another app's page and arrives at the
  wallet sees "Wallet … Log in to continue" with one button, as if
  they had no account, and nothing says what they came for
  (`ui/src/components/sign-in-card.tsx:18-34`). Two presses stand
  between an app's button and the wallet's question.
- The wallet's own `/withdraw` page was seen to fail for a token the
  account had never accepted (unconfirmed: from a discarded run). The
  page does not accept first.
