# The read grant: an app reads the user's balances and accepted tokens, on the device

An example of two apps cooperating on the client side, in the manner of OAuth: an
app's client plugin (an exchange, for one) asks the tokens client plugin for
permission to read the user's balances and accepted tokens; the user is asked once and
decides; the app then uses them on the device (showing the markets that apply to the
user, filling a deposit form with the user's maximum). Nothing is added to the chain
and nothing is asked of the node on the app's behalf that the user's own wallet does
not ask for itself.

## What needs the grant, and what does not

- **An app reads its own addresses without asking.** An address of the token service
  has a trustee and a beneficiary. Where the asking app's own account is one of them
  (a deposit the exchange holds for the user, what the bridge holds, the fuel the
  resource app holds), the row is the app's own: its service has it already. The
  wallet's plugin answers that to the app's plugin with no grant and no question, and
  whichever page began the chain of calls:
  - `held_by_app(token, page) -> Connection<Held>`: what the ASKING app holds for the
    signed-in account in one token (`custodian` is always the asking app), paged
    forward at the node. It takes no account: which app asks is the sender the host
    stamps on the call, and the node is asked for that trustee's rows alone. An app
    cannot ask it about another app's holdings or about the user's own balance.
  - `first_fuel(token)`: for the resource app, the first movement into the fuel it
    holds for the account.
  - `transfers_with_app(token, page) -> Connection<AppTransfer>` (gofractally/psibase#3209):
    the signed-in account's transfers the ASKING app took part in (the app is the trustee
    or the beneficiary of the address the funds left or of the one they went to), newest
    first, each as the token service's log holds it. It takes no account either. The
    user's transfers with anybody else are not in it, and what the sender of a transfer
    that waited said is told only where the app is a party of the address it waited at.
    As a live query it is the field `transfersWith`.
- **A read about anybody else's addresses needs the user's grant**: the user's own
  balances, which tokens they accepted, what another trustee holds for them. That is
  the rest of this page, and it is unchanged: asked once, kept on the device, and
  answered only while the app acts for its own page.

## The convention

- **One grant for a user and an app**, kept on the device by the wallet's client plugin
  (its persistent table `Reader`, a row for `(user, app)`), with the user's answer
  either way. Another account of the same device is not covered; another app is not
  covered; another device asks again.
- **The scope**, in the words the user is shown: "<app> wants to read, on this device:
  your balances; what waits for you to accept; which tokens you have accepted or rejected."
  - balances: the user's OWN balances, by token (number, what the token is called, precision, amount).
    What others hold for the user (deposits with an exchange, fuel) is not in them: each
    trustee knows its own, and reads its own without this grant (`held_by_app`, above).
  - what waits for the user to accept (gofractally/psibase#3034): for a token the app
    asks about, ONE figure beside the balance: the sum of what was sent to the user of it
    and is theirs to take now. An app that shows 0 for a coin the user was just sent can
    then say that it waits in the wallet, and lead there; it is the user who accepts, in
    the wallet. Nothing else of those transfers is told: not who sent them, not how many
    they are, not their words or their time. Not in the sum: a transfer the token's
    issuer froze, one the user has already decided (its transaction is on its way), what
    the user sent that waits on somebody else, and what an app or an account holds for
    the user otherwise. Where the wallet does not hold all that is held for the user
    (its first hundred rows) it gives no figure rather than one that says too little.
  - accepted tokens: for each token the user has accepted, `accepted` or `rejected`
    (accepted, and refused from now on).
- **The app asks with `request_read()`**; the reads ask nobody.

## The functions (tokens client plugin, for another app's plugin)

| function | answers |
|---|---|
| `request_read() -> String` | `"granted"` or `"refused"` once the user has decided, and from then on without asking again. Until then the call fails with `needs-user` (as every question a plugin puts to the user): the wallet's own view is brought forward with the question, and the call is delivered again when it is answered. Only the app the user is in asks. |
| `balances_of_user(page) -> Connection<UserBalance>` | `{ token_id, label, precision, balance }`, by token number (`label`: what the token is called, `TokenInfo.label`) |
| `balance_of_user(token) -> OneBalance` | one balance: `{ units, text, waiting, waiting_text }`; `waiting` is what waits for the user to accept, null where the wallet cannot say. The live query's `userBalances(tokens)` answers the same for a list |
| `acceptances(page) -> Connection<AcceptanceOf>` | `{ token_id, state }`, `state` `"accepted"` or `"rejected"` |
| `acceptance(token) -> String` | `"none"`, `"accepted"` or `"rejected"`, read from the node as the account reads its own balance's row |

Without the grant each of the four reads fails with the kind **`not-granted`** (the
failure's text begins `not-granted: `), whether the user was never asked or said no:
distinct from `"none"`, so the app knows to ask. `acceptance(token)` is under the
grant too, because token numbers can be tried one after another.

The lists come from the wallet's tables, which hold the user's first hundred lines by
token number; `acceptance(token)` and `balance_of_user(token)` read one token by its
key, whatever the user holds.

Names in the client API (`client-plugin/api`): `read::{GRANTED, REFUSED, NOT_GRANTED}`,
`accepted::{NONE, ACCEPTED, REJECTED}`.

### Where the names differ from what was first asked for

- The balances are `balances_of_user(page)`, not `balances()`: `balances` is the
  wallet's own view's method (its rows carry what is held for the user too), and one
  name answers one shape. The row's fields are `token_id` and `balance`, as that
  function already had them.
- `acceptances` takes a page and answers a connection, as every list of a client
  plugin does.
- The wallet's own view's former `acceptance(token) -> Acceptance` (the record with the
  token and the issuer's standing) is now `acceptance_state(token)`.
- "Not granted" is a failure (`not-granted`), not a value.

## How the user is asked, and where

The client-plugin host has a way for one plugin to put a question to the user, and
this uses it; nothing new was made:

- The host tells a plugin who is calling: `host::sender()` is the app whose plugin
  sent the call, `host::origin()` the app whose view started it.
- The wallet writes the request down (its table `Asked`), asks the host to bring the
  wallet's own view forward (`host::present("request", id)`), and answers the caller
  `needs-user` with the request's id. The view shows the question and tells the
  plugin the decision (`decide(id, allow)`); the host delivers the caller's call again.
- In the terminal client the wallet's view shows it (`cli-view`). In a browser it is
  the wallet's approval page, `https://tokens.<network>/approve.html?request=<id>&user=<account>`,
  which now knows this kind of request: it names the app, says the scope in the words
  above, and offers "Let @<app> read these" and Decline.

The words say what is shared and with whom. They do not say that the data cannot
leave the device: the platform does not hold the receiving app to that.

A refusal is kept too, so that an app cannot ask until it wears the user down: it is
told `"refused"` and is not put before the user again until the user has the wallet
forget the answer.

## What an app must not do with it

- Send it to its server, or to anybody else's: it was given to the app's code on this
  device, for what the user sees on this device. Nothing enforces this; it is the
  app's undertaking, and the reason the grant is asked for by name.
- Treat an answer as proof. It is the user's own device speaking. What needs to be
  true on the chain is checked by the chain.
- Keep it past the grant: an app that is told `not-granted` drops what it read.

## How the wallet shows and revokes it

- The wallet's Settings page, "Apps that can read your balances": each app the user
  decided about, with **Revoke** (for one that was allowed) or **Forget** (for one
  that was refused). Either removes the row: the app reads nothing more, and if it
  asks again the user is asked again. (The client plugin's `readers(page)` and
  `forget_reader(app)`, for the wallet's own views only.)
- The terminal wallet's Permissions screen lists and forgets them as before.

## The legacy plugin

An app that has only a legacy plugin (Escrow today) has one
read there: `helpers.acceptance(token-id) -> none | accepted | rejected`, behind the
legacy permissions prompt (the user allows the app once). It has no list of accepted
tokens and no balances beyond what `helpers.get-user-balances` already gave under the
same prompt.

## Tests

`client-plugin/tests/callers.rs`: what an app reads without the grant and what it does
not (`an_app_is_told_what_it_holds_itself_and_nobody_elses_under_any_origin`,
`the_resource_app_reads_the_fuel_it_holds_whatever_page_began_the_chain`,
`a_read_of_the_persons_own_balances_is_still_refused_on_a_chain_another_app_began`).

`client-plugin/tests/wallet.rs`:
`an_app_reads_the_users_balances_and_accepted_tokens_only_under_the_users_grant` (not
granted; asked and not yet decided; granted, with the three answers of `acceptance`;
a second app not covered, then refused; revoked) and
`one_users_grant_says_nothing_for_another_user_of_the_same_device`.
`plugin/src/logic/tests.rs`: `another_app_is_told_one_of_three_things_about_the_user_and_a_token`.
`ui/src/approve/ask.test.ts`: the question's words on the approval page.

Not run: the approval page and the Settings list in a browser, and the terminal
client's `rust/clpsi/tests/wallet_test.py` (its test plugin now asks with
`request_read` before it reads).

## For review

1. **A refused app is told `"refused"` and is not asked about again** until the user
   forgets the answer in the wallet. The other choice: every `request_read` asks anew.
2. **A granted app's plugin reads only while it acts for its own page** (the chain of
   calls began in that app's view), as `request_read` does. The other choice: whichever
   app's view started the call.
3. **The lists are the wallet's first hundred lines by token number.** The other
   choice: page on at the node, as the wallet's own lists do.
4. **The legacy plugin's one read uses the legacy prompt at "High" trust**, which also
   lets that app call the wallet's other High functions for the user (that is how the
   legacy permissions work). The other choice: no read in the legacy plugin at all.
