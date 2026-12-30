# Signing checks

[Client plugins](../client-plugins.md) / [Transactions](transactions.md)

The broker decides whether the user is asked. The host that reaches a key checks once more,
from the bytes it is about to sign: one function, taking the PACKED transaction and labelled
claims, with its stores behind an interface, so that the check, the stores and the consent
page can move together to the origin that holds the key. (Browser:
`checkHostTransaction(packed, claims, stores)` in `Supervisor/ui/src/host/consent.ts`, made by
the host, by the frame of the page that asked, and by the signing frame before it starts
the transaction.) The claims and whose word each is: the page's app `p` (the origin the
browser recorded for the page that asked), the user `u` (who the host runs as), the opener
(the plugin that submitted: the broker's), and the broker's fields about the
transaction: `confirm`, `under` (the service whose plugin submitted under a standing
permission, set only when that is why nobody is asked) and `joined` (the other services
whose plugins added actions with the user's approval). No plugin can set any of them.
(The broker's code can also put first the actions a fuel app's plugins added, and count
them, `fuel`. None of them is an account-control service's action: where what was added
holds one, nothing is put first and the transaction goes on without it. The
browser host names no fuel app and takes no such count; the terminal does both:
[terminal status](terminal-status.md#fuel-and-assembly).)

A transaction for a page of `p` as `u` is signed if and only if every action's sender is
`u`, the legacy key store has `p` entered as `u`, there is at least one action, and
EXACTLY ONE of:

- **OWN**: `confirm` false, no `under` or joined services; every action
  belongs to `p` or a service it represents (see [restricted services](#restricted-services)).
- **STANDING**: `confirm` false, `under` = `s` (not `p`); every action's service
  is `s`; `s` is not on the denylist; the legacy key store has `s` entered as `u` too (_a kept grant
  needs its app's session_: this is where the one-app-logout condition is enforced for a
  transaction). `under` is the broker's word that `s`'s own plugin built every action and
  said its [standing permission](#standing-permissions) covers them. `under` = the file store signs a write into `p`'s own folder in
  its pinned shape and nothing else.
- **JOINED**: `confirm` false, no `under`. The broker names each joining service
  and its plugin's approval (`once` or `standing`). See
  `packages/user/Supervisor/SHARED-TRANSACTION.md` for the allowed actions.
- **CONFIRMED**: `confirm` true. REFUSED until the consent page exists; then a one-use,
  short-lived grant for exactly the bytes about to be signed.
- **BACKGROUND**: for a transaction NO PAGE ASKED FOR, and for no other (the host's own
  mark, set only where no page's call is at the root): `confirm` false, `under` = `p`
  itself, nothing joined, no evidence;
  every action's service is `p`; `p` is not on the denylist; nothing is published with
  it; and the user has "Background transactions" switched ON for `p` on this device, read
  at that moment from the host's own record, which no plugin and no page of an app can
  write. A page of `p` must be open WHERE THE PERSON CAN BE TOLD: in the browser a page
  of `p` that the dock (Home) carries, and it is signed through that page (the app open
  at its own address only is refused). _Every one is told to the person_, once, when the
  network has answered: the app, the time, applied or not, and the words the plugin gave
  `submit_under`, shown as the app's own (the browser host posts it to the dock's top
  page and to no other window). The whole rule, the calls an app asks and is woken by,
  and where the switch is kept: `packages/user/Supervisor/BACKGROUND-SEND.md`. Without
  the mark, `under` = `p` is refused as before.

The branches are exclusive on the broker's fields: `under`, `joined` and `confirm` cannot be combined.

_Group trust is about entry only._ The vault may let every app of a trusted group (a named
set of apps with an owner; the network's own apps are the first) be entered without a
question at the vault. That is a rule of ENTRY, decided by the vault. It does not make one
member's request to another member's service pass without confirmation, creates no standing
permission and touches no spending: STANDING is still the row `s`'s own plugin keeps for
that one pair of apps, made by the user in `s`'s own view, and that plugin's decision.
Whether a group should ever be the unit of a standing permission is an open question of this
design, to be decided once for both.

## Safari and session isolation

_A limit on WebKit (Safari), and it is one of function, not of speed:_ who an app is entered
as is read from the legacy key store's sealed record, which a frame cannot read there (the client
key is in a cookie). For the page's own app the legacy key store is asked instead, so OWN
works; for the app that keeps a standing permission nothing can establish its session, so
STANDING is refused on WebKit: the check finds no session for `s` (`host/frame.ts`,
`enteredAs`) and fails closed. There is no browser test; it follows from the record not being
readable. What lifts it is open (gofractally/psibase#2376); the vault's origin is apart under
each site in Safari too.

_What Safari keeps apart, as checked on Safari itself_ (26.3.1, macOS, HTTPS on a registered
domain; gofractally/psibase#2376 has the table; iOS, a private window and the removal of
script-written storage after seven idle days were not checked). A document of the
supervisor's origin framed under one app's page wrote to every kind of storage; the same
document framed under ANOTHER app's page, and opened as a page of its own, then saw: no
`localStorage`, no IndexedDB, another `SharedWorker` of the same name, not the Web Lock, no
`BroadcastChannel` message; cookies, set by script or by the server, it saw, and they were
sent with its requests. A second tab of the same app saw everything. So on Safari the
partition is per top-level ORIGIN (two subdomains of one domain are apart), the frame's
storage is not even what the supervisor's own top-level pages have, and **cookies are the
only thing in the browser that is one for all apps' pages.** What follows for what is
described in this design, each a FAULT against the rule that the supervisor's origin is one
store for every app's page, not a limit to accept:

- a client plugin's persistent tables (IndexedDB), including the rows that hold its
  standing permissions, and the lock that makes a table's read-modify-write exclusive hold
  within one app's pages only; together with the session (above) this is why STANDING is
  refused there;
- the floor record and every `storage` event (`localStorage`) stay within one app's pages:
  a reload of the same app's page is covered, another app's page is not, and nothing in the
  browser tells one app's frame that the user signed out under another's;
- "one host per user" is one host per user AND app there (tabs of one app share it): one
  event socket per app the user has open, a floor per host, each app's transactions
  serialised only among themselves, and a plugin that another app addresses is NOT loaded
  because its own app's tab happens to be open;
- the legacy key store's sealed session records are in that same `localStorage`: a frame reads
  only what a supervisor frame under the same app's page wrote.

Where these records should live so that they are one on every engine is open
(gofractally/psibase#2376; upstream moved the legacy store's records to the node for this
reason, gofractally/psibase#2134, not on this line). A run on the WebKit build that
Playwright ships is NOT evidence for Safari: that build shares `localStorage` and delivers
`storage` events across top-level pages, which Safari does not.

_A limit where there is no SharedWorker, and on Safari between two apps' pages (their
workers are apart: above):_ each tab's frame then has a host of its own, so a
write in one tab is not a floor for a host ALREADY running in another tab: that tab may be
answered, for about a block, as of the block before the other tab's write. A host started
or joined after the write is covered (the signing frame's record of the receipt's block,
see [browser receipts](browser-status.md#reads-and-receipts)), and with a SharedWorker the user's tabs share one
host and one floor.

`host/frame.ts` checks `enteredAs` rather than the browser name.
See [session storage options](work.md#safari-sessions-and-grants).

## Standing permissions

_Whose the decision is._ A standing permission is the CLIENT PLUGIN's that keeps it. The
plugin of `s` writes it down when the user gives it, in its own saved rows (it reads and
writes them through the host's tables), and decides each time whether it covers what is
asked. The host keeps no record of its own that a permission was given, and there is no
host service that tells it of one: a second copy of "there is a grant" outside the plugin
would be a second place that decides, knowing nothing of the grant's terms. So a
transaction `under` `s`, and a joined action said to be `standing`, are signed on `s`'s own
plugin's word, exactly as a joined action said to be allowed `once` is. What the host and
the broker still hold is everything that is not the plugin's to say: WHOSE plugin built
which action (a plugin speaks for its own service's actions, and those of a service it is
the front of, and no other), that `s` is entered as `u`, which services may be spoken for
this way at all (the denylist below, and the one of them that may join), and the pinned
shapes. `eraseHostKept()` ("Erase what this browser kept") removes the plugins' tables, the
permissions among them; on a new device the plugin has no row, so the user gives the
permission again there.

Legacy plugins and client plugins keep grants separately.

## Restricted services

_The denylist_ (policy, by service, in the check): STANDING is refused for, and no
confirmation approves, actions of the account-control services: every service whose name
begins `auth-` (`auth-sig`, `auth-any`, `auth-delg`, `auth-dyn`, `auth-none`, `auth-rcovr`),
`accounts` (and `setcode`, whose actions are `accounts`'s: it names it as its front and has
no page), `staged-tx`, `packages`, `transact`, `key-roots`. Their actions are sent only from
their own apps' pages (OWN). Such an action is approved in a page of its owning app, and a
host's question about a whole transaction is not that approval: a transaction the user would
be asked about that holds one is refused by the broker where it leaves (`hand_to_driver` in
`rust/psibase_broker`), for the terminal and a browser alike, and no host is handed it.
`key-roots`'s actions are never an app's: the host adds them
itself (the publication suffix, and the person's remove in the dock). The `auth-` rule is a match on the name's beginning: an account
anybody creates with such a name (`auth-foo`) is denied STANDING too, whatever it is. That
errs on the safe side: its own pages still send its own actions, and nothing is signed for it
under another app's page without the user.

`DENIED`, `DENIED_PREFIX` and `FRONT` in `host/consent.ts` define the mapping.
`host/publish-roots.ts` handles publication and removal.

## Checking the final bytes

_Nothing is added after the check._ The check answers the exact list of actions it allowed,
and whoever signs compares what it is about to send with that list, action for action and
byte for byte (expiration, tapos and claims are the signer's and are outside the
comparison). In the browser, where [the host makes the transaction itself](browser.md#signing-and-the-legacy-bridge),
it packs the checked list, and reads the bytes back with its own reader BEFORE the vault is
asked: a transaction whose actions are not that list, or 32 bytes that are not its hash for
the head that was read, are handed to no key. Where the [legacy bridge](browser.md#signing-and-the-legacy-bridge)
packs the transaction (an account that signs another way): the transaction
that is pushed is unpacked and compared with the checked list before it leaves; one that
differs is not sent, and exactly one push must have been seen to pass that comparison: a
legacy plugin that sent nothing, or sent by a path the comparison does not see, has not sent
the checked transaction and the request fails. On both paths the record that leaves is held
to the same comparison. _The claims and the proofs are inside the
comparison_ (`whyNotSigned`): what leaves has the vault's key claim and proof and then
EXACTLY the checked evidence, claim for claim and proof for proof, in order; a transaction
checked with no evidence leaves with none. The vault's claim is ONE claim of a key
verifier, and it must be the key the vault signed with, its proof THE SIGNATURE IT
MADE: every signature of the legacy path goes through the frame's `sign`, which keeps
both for the comparison, and exactly one must have been made (the host that makes the
transaction itself asked the vault for it). Or it is NONE, for an
account whose auth service asks for no key, and then the transaction has no evidence
either. The bytes must be one signed transaction in its one form, with no subjective data.
Outside the comparison are the tapos, which key the user's account has on the chain (the
claim is compared with the key that signed, not with a key read from the chain), and the
hash the signature is over (the chain's verify service checks it against the transaction
it receives).

**An account that signs another way cannot use the host.** The browser host signs for an
account whose auth plugin answers one key claim (`auth-sig`, `auth-recover`) or none
(`auth-any`). For an account of `auth-sig` and of `auth-any` the host makes the transaction
itself, from the account's record on the chain; for any other the account's auth plugin
answers, through the legacy bridge. An account whose auth plugin answers a claim of a verify service that is not
a key verifier, or more than one claim, is refused for EVERY client plugin's transaction,
and only where the transaction leaves, after its signature was made and dropped; the
refusal says so ("this account signs with ...; the host signs for an account that signs
with ONE key ... or with none ..., so this account cannot use an app's client plugin
here"). No auth service in the tree does that today (`auth-delg`'s plugin answers neither
and `auth-dyn` has none of its own); one that is added must be met by the host's
comparison first.
