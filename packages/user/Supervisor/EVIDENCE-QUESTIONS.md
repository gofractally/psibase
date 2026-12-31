# Evidence: attaching a proof to another app's transaction

## The plugin-side call (BUILT; this is the contract)

```rust
// rust/psibase_client_plugin/src/host.rs
impl SharedTransaction {
    /// Attaches evidence to the transaction, and NO action.
    pub async fn evidence(&self, verify_service: AccountNumber, claim: Vec<u8>, proof: Vec<u8>) -> Result<()>;
}
// The host call under it:  fn tx_prove(handle: u64, evidence: Vec<Evidence>);
// Evidence { verify_service: AccountNumber, claim: Vec<u8> /* 1..=64 bytes */, proof: Vec<u8> }
```

The pattern, for the relay ("bridge client app asks relay client plugin to add the
claim, like exchange asking wallet"):

```rust
// bridge's plugin, serving its own view's request:
let tx = host::open_transaction().await?;
tx.add(method!("receive"), psio::to_pssz(&(channel, checkpoint, events, message))).await?;
relay::proxy().prove_into(/* what to prove */).await?;                // relay's own method; no handle is passed
tx.submit().await?;                                                   // signed UNASKED

// relay's plugin, in `prove_into(...)`: the transaction of the plugin that asked, by the client's word
host::join_callers_transaction().await?.evidence(account!("verify-rly"), sha256_of_the_claim.to_vec(), proof).await?;
```

What a plugin author needs to know:

- **Who may attach:** the opener, or a plugin serving a request the opener made for that
  transaction. The handle alone is not enough ("this transaction is not yours to attach
  evidence to: its opener did not ask you").
- **Whose verifier:** each piece is the ATTACHING plugin's. Its verify service must be
  that plugin's app's own account or an account of its own package, never a key
  verifier. Relay's plugin may attach `verify-rly`; bridge's plugin may not ("verify-rly
  is not a verify service of bridge's").
- **Attached evidence needs no question to the user**, because it adds no action: the
  transaction is still only the page's own app's actions, which are signed unasked
  with or without a proof.
- **Attached evidence and another app's ACTION cannot share one transaction.** If any
  plugin adds an action of another service (the wallet's `deposit_into` or
  `accept_into`, or relay adding relay's own action), the transaction has to be
  confirmed or be under a standing permission, and with evidence it is then REFUSED
  ("a transaction with evidence is one app's own: it is not confirmed and not under a
  permission"). An app that needs a deposit and a proof uses two transactions, until
  CONFIRMED is opened to evidence, which this does not do.
- **Bounds are the transaction's, over everybody who attaches:** 8 pieces, 1 MiB of
  proofs together (a browser's signer: 256 KiB a proof), a claim of 1 to 64 bytes.
- The first `evidence` of an app's plugin may wait while the host reads from the chain
  which verify services are that app's; the call has no time limit of the plugin's.
- Not from the network's terminal page (no evidence is signed there), and not for an
  account whose auth asks for anything but one key claim.

Where it is: `host.rs` (`tx_prove`, `SharedTransaction::evidence`); the broker
(`broker.rs`: `tx_prove`, `Submit.evidence_by`); the browser's check (`consent.ts`: each
piece against the list of the app that attached it, `by`); psicl follows the broker;
`client-plugins.md`, evidence rule 2. Tests: the broker's six (`tx_prove`), the check's
five (`evidence.test.ts`, "ATTACHED"), the host's (`host-evidence.test.ts`), psicl's
driver test, and two steps "ATTACHED" in `client-host.mjs`.

# The questions that led here


Written for the coordinator before section D was built: A to C describe the code as
it was before `tx_prove` (the rule of A still holds, now for the app whose plugin
attaches). Where it says "my reading" it is not a fact of the code. Sibling of `OUTSIDE-HOSTS.md` (gofractally/psibase#2456).

The case as it now stands: the RECEIVING app's own action carries the proof.
Under bridge's page, bridge's plugin submits `bridge.receive(...)` with evidence
whose verify service is `verify-rly`, which Relay's package installs. Every action
is the page's own app's (the branch OWN of `consent.ts`).

## A. May bridge's plugin name `verify-rly`? No, as the code is

**The relay builder's reading is right.** What is compared, in both hosts:

- The broker refuses a piece of evidence whose verify service is not on the list
  the HOST gave it for the app whose plugin submits (`Broker::set_allowed_verifiers`;
  it asks with the host call `verifiers`), and `consent.ts` asks the list again
  before signing, for the page's app (`stores.verifiers(page)`), and compares each
  piece's `verifyService` with it by name. No list (it could not be read): every
  evidence is refused. A key verifier (a checker account of the one table of
  key types: `verify-k1`, `verify-r1`, `verify-br1`, `verify-384`) is refused
  whatever the list says.
- The list is read from the chain with nothing the plugin said
  (`host/verifiers.ts` `readVerifiers`; psicl `driver.rs` `verifiers_of`,
  `package_accounts`, `allowed_verifiers`: one rule, mirrored). For app `a` it is:
  1. `a` itself; and
  2. every account that ONE installed package lists together with `a`
     (`packages` service, `installed { owner accounts }`), where that package's
     recorded owner (the account that sent `postinstall`) is `a`'s owner, and which
     is OWNED NOW by `a`'s owner: its auth service, as `accounts` says now, is
     `auth-delg`, and `auth-delg`'s row for it names that owner. `a`'s owner is read
     the same way; an app with no such owner may name itself only. At most 32
     accounts of the package are read.
- So for bridge: `bridge`, and the accounts of the package that lists `bridge`
  under bridge's owner. `verify-rly` is listed by Relay's package, not by that one:
  refused ("verify-rly is not a verify service of bridge's"), even where one account
  owns both packages. The rule is per PACKAGE ROW, not per owner.

## B. Why "the same package"?

**What is written down.** `client-plugins.md` (rule 1 of evidence) and the two
hosts' comments explain how the list is made trustworthy, not why another package's
verifier is kept out: `packages.postinstall` records what its sender says under the
sender's own name (and refuses an account the sender does not control), "so only the
owner of an app speaks for it"; and a row is of the day of the install, so each
account's owner is read again now. The intent that can be read from it: default
deny, and an app's plugin brings only claims that its own owner's code checks.

**What an app could do if it named a verify service it does not own.** My reading,
case by case:

- *To the user, through the user's own authority:* nothing more. In OWN every
  top-level action is sent by the user to the page's own service, and the user's
  auth service is the only one consulted. The host already refuses an account whose
  auth asks for anything but one key claim, and the signer's key claim stays first.
  A foreign verifier's claim cannot stand in for anybody's signature unless it is a
  key verifier, and those are banned by name.
- *Through other services:* claims are the TRANSACTION's. A service that bridge's
  action calls inline can see them too. If some service S treats "a claim of
  verifier V is present" as permission and does not look at who called it, then any
  app that may name V can make S act, with a proof that is public (a merkle proof is
  not a signature: anyone can fetch and replay it). The same-package rule shuts that
  out without the host having to know which services read claims that way. This is
  the one real difference I find, and it is also exactly what the relay now WANTS:
  `bridge.receive` calls relay, which accepts the fact because `verify-rly` checked
  it. Whether that is safe is S's own rule about its callers, not the host's.
- *The node's cost:* a proof is not billed to its sender (#2367), up to 1 MiB a
  transaction, run by the named verify service. With its own verifier an app burns
  that time in its own owner's code; with any verifier it can pick the most
  expensive one on the chain. The amount is bounded the same either way.
- *Side knowledge:* I find nothing. A verify service answers yes or no to bytes
  the plugin supplied; the plugin learns only whether the transaction was accepted.

So the coordinator's guess is right for the user. What the narrow rule buys is
defence in depth for OTHER services that count a claim as authority, plus a smaller
choice of unbilled code to run.

## C. A widening by package dependency: considered, NOT to be built (see D)

Kept for the record of why: the owner's answer is the pattern of D, which needs no
widening of whose verifier an app may name.

**What the chain has.** `InstalledPackage` (`packages`) holds `name`, `owner`,
`accounts`, `services` and `depends` (a list of `PackageRef`: a package NAME and a
version requirement, no owner). Installed packages are keyed by (name, owner), so
two owners can each have a package of one name. `postinstall` lists only accounts
its sender controls.

**The rule, stated so that both hosts can keep it:** a plugin of app `a` may also
name account `v` when

1. an installed package P lists `a`, P's owner is `a`'s owner now (as today), and
   P's `depends` names D; and
2. an installed package Q is named D and lists `v`; and
3. `v` is OWNED NOW by Q's owner (auth service `auth-delg` now, and its row names
   Q's owner); and
4. `v` is not a key verifier.

Direct dependencies only (not what D depends on). The version requirement is not
evaluated: the name is what is matched.

**What must be understood before agreeing.** `depends` is whatever P's owner wrote in
P's own metadata. So this rule lets an app's owner opt in, by a statement on the
chain, to ANY verify service that belongs to some installed package: it is "any
packaged verifier the app's owner has declared", not a proof that the app really
uses that package. And D is a name: if two owners have a package named `Relay`, the
accounts of both become nameable (each still has to be owned by its own package's
owner, so nobody can smuggle `verify-rly` into a package of theirs, and an impostor
package only adds the impostor's own accounts, which an honest plugin never names).
If that is too wide, the tighter form is "D's owner must be `a`'s owner or one of a
fixed set the network names" (Relay being a system package); it needs a place for
that set.

**What it needs in both hosts** (the broker and `consent.ts` do not change: they
take the list):

- `host/verifiers.ts` and psicl `driver.rs` (`verifiers_of`, `package_accounts`,
  `allowed_verifiers`), kept in step as now:
  - read `depends { name }` with `owner accounts` (and `name`) of installed packages;
  - today the read stops at the first page that has `a`'s package: it has to go on
    (or ask `packages` by name) until every D is found, within the same bound of
    pages; a D that is not found within it allows nothing;
  - read the auth service and the owner now of the dependency packages' accounts,
    in the same two requests as for P's accounts, and compare each with ITS
    package's owner (today everything is compared with `a`'s owner);
  - one cap over all of it (today 32 accounts of P): say 32 for P and 32 for the
    dependencies together, the rest not allowed, in name order as now.
- `client-plugins.md`, rule 1.

**The test that proves an app cannot name a verifier of a package it does not depend
on**, at the three levels there are today:

- The rule, as a table, in both hosts with one fixture (`verifiers.test.ts`; psicl's
  `allowed_verifiers` tests): P = {bridge, r-bridge} owned by `bob`, depends
  [Relay]; Relay = {relay, verify-rly} owned by `root`; Other = {other, verify-oth}
  owned by `root`, not depended on. Expect `verify-rly` allowed and `verify-oth`
  NOT; then each condition broken in turn: P does not name Relay; P's recorded owner
  is not bridge's owner now; `verify-rly`'s auth service is no longer `auth-delg`;
  its owner row names someone other than Relay's owner; a second package named
  Relay, owned by `mallory`, listing `evil-v` (allowed only if `mallory` owns it
  now, and it never brings in `verify-rly`); a key verifier listed by a dependency;
  a dependency of a dependency.
- The broker: evidence naming `verify-oth` is refused before anything is handed to
  the host (there is such a test for the present rule).
- Live, as the existing evidence steps (`rust/psicl/tests/evidence_test.py`; the
  EVIDENCE steps of `client-host.mjs`, which read what is PUSHED): an app whose
  package depends on the test verifier's package has its transaction pushed with the
  claim; the same plugin under an app whose package does not is refused with
  "… is not a verify service of …'s" and NOTHING is pushed.

## D. Evidence on a joined transaction: the design (BUILT as written; the contract is at the top)

The owner's words: "bridge client app asks relay client plugin to add / check the
claim like exchange asking wallet". Bridge's plugin opens its own transaction with
its own action `bridge.receive(channel, checkpoint?, events, message)`, hands the
transaction to RELAY's plugin, and relay's plugin attaches the evidence:
`Claim{verify-rly, sha256 of the claim's content}` and its proof. Nobody names
another package's verifier.

### What exists today (the code)

- A shared transaction: `tx_open` gives the opener a handle; `tx_add(handle,
  actions)` adds actions stamped with the CALLING plugin's own service; `tx_submit`
  and `tx_drop` are the opener's alone (`broker.rs`).
- **Who may add is not the handle alone.** `tx_add` is allowed to the opener, and to
  another plugin "only while it serves a request that the opener made, directly or
  not, for this transaction's" (`descends(serving, tx.request)`). A plugin that
  learned the number some other way is refused: "this transaction is not yours to
  add to: its opener did not ask you".
- `tx_add` takes actions and nothing else; a shared transaction carries no evidence.
  `submit_with` (evidence) stamps every action with the plugin's own app.
- Whether the user is asked: `must_confirm(own_view_asked, opener, actions)` is true
  unless the opener's own app's view asked its plugin for the transaction, directly
  (the request the plugin served when it opened and when it submitted was sent by
  `<app>/view`: the broker's `Asker::OwnView`), OR when any action's service is not
  the opener's app. Then `confirm` is set, unless a standing permission covers it.
- A transaction with evidence that needs confirming or is under a permission is
  refused, by the broker and again by `consent.ts`.

### The rule proposed

1. **A new host call, `tx_prove(handle, evidence: Vec<Evidence>)`** (plugin side:
   `SharedTransaction::evidence(verify_service, claim, proof)` on a transaction
   opened or joined). It attaches evidence and no action.
2. **Who may attach:** exactly who may `tx_add` today: the opener, or a plugin
   serving a request that descends from the opener's request for that transaction.
3. **Each piece is attributed to the plugin that attached it** (the broker stamps the
   attaching plugin's app on it, as it stamps a service on an action; a plugin
   cannot say whose it is), **and its verify service must be on the host's list for
   THAT app**: the app's own account or an account of its own package under its
   owner, read from the chain as now (`verifiers.ts`, `verifiers_of`). Never a key
   verifier. No list for that app: refused.
4. **The transaction's ACTIONS are judged as today, against the page's app**, and
   the existing rule stays whole: a transaction with evidence is signed only as OWN
   (the view that started it is the opener's app's, and every action is the
   opener's app's). So a joiner that attaches evidence adds no action in effect: if
   any plugin adds another service's action, the transaction needs confirming or a
   permission, and with evidence it is refused. (Consequence: a wallet
   `deposit_into` and attached evidence cannot be in one transaction until
   CONFIRMED is opened to evidence, which this does not do.)
5. **Bounds are the transaction's, over all who attach:** at most 8 pieces, proofs
   1 MiB together, a claim 1 to 64 bytes. Checked by the broker at each `tx_prove`
   and at `tx_submit`, and by the host from the bytes before signing.
6. **What is signed** is as for `submit_with`: claims = the signer's key claim, then
   the evidence's claims in the order attached; proofs = the signature, then the
   evidence's proofs.
7. Unchanged: none from the network's terminal page; none on an account whose auth
   asks for anything but one key claim.

For the relay: bridge's page → bridge's plugin `tx_open`, `tx_add(bridge.receive)`
→ calls relay's plugin with the handle → relay's plugin `tx_prove(verify-rly, …)`
(verify-rly is of relay's package: allowed FOR RELAY) → bridge's plugin
`tx_submit`. Origin = opener = bridge, every action bridge's: OWN, signed unasked.
Bridge's plugin attaching `verify-rly` itself: refused ("verify-rly is not a verify
service of bridge's"), as today.

### What stops abuse

- **A plugin cannot attach to a transaction it was not asked into.** Rule 2 is the
  broker's own knowledge of who is serving whose request; no number passes between plugins.
  Only the opener submits, and it can drop the transaction instead.
- **A joiner cannot bring a claim that speaks for anybody's key** (key verifiers
  banned by name, the signer's key claim stays first), **nor one of a package that
  is not its own.** What it can bring is a claim its own owner's verify service
  checks, into a transaction whose only actions are the opener's own. Claims are
  the transaction's, so the opener's action (and what it calls) can see it: that is
  the purpose. An opener that asks a plugin with its transaction open trusts that plugin
  with up to the transaction's evidence budget, as it trusts the wallet with an
  action in `deposit_into`.
- **A hostile page cannot use it to get anything signed that is not its own
  action**, because rule 4 is unchanged.
- **Who is charged:** the signed-in user, as for every transaction: the claims are
  bytes of the transaction and are billed with it (at most 8 × 64). Proofs are not
  billed to anyone today (#2367): that is why their bound is the client's, and it
  does not grow (1 MiB for the transaction, whoever attached).

### Does the user have to be asked?

No. And it is LESS than `deposit_into`, not the same: `deposit_into(tx, token,
kind, amount, memo)` has the wallet's plugin ADD THE WALLET'S ACTION (a `transfer`
of the user's tokens into what the calling app holds for them) to the app's
transaction. That makes the transaction cross apps, so it is signed only after the
user's confirmation, or unasked under a standing permission the user gave that app
in the wallet. (In a browser the confirmation cannot be asked yet, so there it
works only under a standing permission.) Attached evidence adds no action: the
transaction is still only the page's own app's actions, which are signed unasked
today, with or without a proof.

### What changes where

- `rust/psibase_client_plugin/src/host.rs`: `tx_prove` in the trait;
  `SharedTransaction::evidence`. `Submit.evidence` pieces gain the attaching app
  (`by`), a trailing optional member.
- `rust/psibase_broker/src/broker.rs`: `Tx` keeps its evidence with who attached;
  `tx_prove` (rule 2, bounds, the list of the attaching app: the broker asks the
  host for it with the existing `verifiers` call and the attach waits, as a
  `submit_with` waits today); `tx_submit` hands the evidence on; `submit_with`
  becomes the same thing with the opener as the one who attached.
- `Supervisor/ui/src/host/consent.ts`: in OWN, each piece's verify service is looked
  up in the list of the app that attached it (`by`, the broker's word, as `under`
  and `opener` are) instead of the page's; everything else as it is.
  `host.ts` passes `by` through. `transaction.ts` unchanged (same bytes).
- psicl: follows the broker (`verifiers_of` for the attaching app; what it says a
  transaction carried names who attached each piece).
- `client-plugins.md`, the evidence rules 1 and 2.

### Tests

- Broker (table, beside the present evidence tests): relay's plugin, serving
  bridge's request, attaches `verify-rly` to bridge's transaction: handed on, no
  `confirm`, the piece marked as relay's; bridge's plugin attaching `verify-rly`:
  refused; a joiner attaching `verify-sig` (each key verifier): refused; a plugin
  not serving the opener's request, with the right handle: refused and counted; a
  ninth piece, a 65-byte claim, proofs over 1 MiB across two attachers: refused; a
  joiner that attaches AND adds its own action: the transaction needs confirming and
  is refused for its evidence; attached evidence on a transaction started from
  another app's view: refused.
- `consent.test.ts` / `evidence.test.ts`: a piece `by` relay with relay's list is
  signed for bridge's page; the same piece `by` bridge is refused; `by` an app with
  no readable list is refused; under `confirm` or `under`: refused as now; from the
  terminal page: refused as now.
- psicl (`evidence_test.py`, with the test plugin as two apps) and the EVIDENCE
  steps of `client-host.mjs`: the joined transaction is PUSHED with claims = key,
  then the joiner's; the opener attaching the joiner's verifier is refused and
  nothing is pushed.

## Earlier questions

**`MAX_CLAIM` (64 bytes): settled.** Relay's claims are now 32-byte digests, so the
limit stays. For the record, what I found: the code gives no reason for 64 (the proof
bounds have one: a node does not bill a proof, #2367); nothing downstream depends on
it (I found no limit on a claim in the chain's code; the browser's signer takes
65,536; claims are in the packed transaction and so are billed, proofs are not); a
flat larger number would open nothing, and a limit per verify service would protect
nothing billing does not.

**Evidence under STANDING and CONFIRMED** (no longer needed by the relay, since its
actions are now the page's own app's; kept for when the consent page is designed).

**What the code does.** `consent.ts`: a transaction with evidence is signed only in
the branch OWN (every action's service is the PAGE's app), and each verify
service must be on the host's list for the PAGE's app (`stores.verifiers(page)`).
With `under` (STANDING) or `confirm` (CONFIRMED) evidence is refused. The broker
refuses it earlier in the same words (`broker.rs`: "a transaction with evidence is
one app's own: it is not confirmed and not under a permission"), and refuses
evidence on a shared transaction. psicl follows the broker.

**It is not only that the consent page is missing.** The line in `consent.ts` reads:
"Before the next line, and for good: when the consent page is built, evidence is
still not asked about." And the commit: "one that would need the user's word is
refused, not asked about." So closing CONFIRMED to evidence was a decision, written
down without its reason. The coordinator's reading (refused only for want of the
page) does not match the text; whether the decision should stand is the question.

**My reading of what the rule protects**, from how evidence works:

- Claims are the TRANSACTION's, not an action's: every action in it can see every
  claim. So evidence must never ride with actions of a service other than the one
  whose plugin attached it: a plugin could otherwise put a true claim beside another
  service's action that gives it a meaning nobody intended. OWN guarantees one
  service. A shared transaction does not, and stays closed.
- The host cannot read a claim or a proof, so it can show the user nothing of what
  they assert. OWN needs no showing (the user is in that app, and nobody is asked).
  STANDING signs unasked from ANOTHER app's page under terms the user agreed to
  earlier; with evidence, what those terms cover would include facts from outside
  the chain that nobody showed the user. CONFIRMED asks, and the question could say
  only "with N proofs", not what they prove.

**What an app would gain if they were open.**

- CONFIRMED, for a transaction whose actions are ALL the submitting plugin's own
  service, with verify services from THAT service's list: nothing beyond what a
  confirmed transaction of those actions already has. A proof lets the service's own
  action accept an outside fact; the same service could accept its arguments with no
  proof at all. The user's protection is the question itself, and what it lacks is
  words, not a check. I agree with the coordinator's conclusion under exactly that
  proviso.
- STANDING: the page of app p could have s's proof-carrying actions signed with no
  question at any time, as often as it likes. For relay that is "bridge's page
  delivers messages without asking each time", which may be wanted later, but it is
  a wider door and needs s's plugin to say what its permission covers. I would leave
  it closed.

**The least change, if the owner agrees** (not built):

1. The consent page (the same missing shared UI as the outside-host question).
2. In the broker and in `consent.ts`, CONFIRMED may carry evidence when every
   non-fuel action's service is the app whose plugin submitted (`opener`, which the
   check is already handed), that service is not on the DENYLIST, and every verify
   service is on the host's list for THAT app (today the list is asked for the
   page's app: for a carry it must be the submitting plugin's). Still no evidence
   on a shared transaction or under a standing permission.
3. The signer's key claim stays first, as now.

**Without changing the rule:** if bridge's own service had an action that calls
relay's, bridge's plugin could submit it as OWN with relay's verify service as
evidence, provided that verify service is on bridge's list (the host's rule: the
app's own account, or an account one installed package lists together with the app
under the app's owner). That holds only if bridge and relay's verify service come
from one package of one owner.

**What the consent page would have to show for a relay carry**, so that a person can
judge it. The host can state the first, second and last lines itself; the middle
ones are the service's words and must be marked as such:

- **Who asks:** "Bridge, through Relay" (the page's app, and the app whose plugin
  built the transaction), as the outside-host question says it.
- **What will be signed, by the host's own reading of the bytes:** the account that
  signs; each action as `service.method`, all of one service (relay); "with 2 proofs,
  checked by relay's verify service before anything runs"; and that no action of the
  token service is in it ("moves no tokens": true of the bytes when no action's
  service is `tokens`, though relay's own action may call others; the page can say
  only what is in the transaction).
- **What relay says it does** (the plugin's sentence, shown as relay's, not the
  host's): "Deliver message 41 from chain A", "Register chain A (first time)".
- **What it costs:** the fuel the transaction is expected to use and that the user
  pays it.
- **That it is one use:** these exact bytes, once; nothing is remembered.

The host cannot show what a proof proves. The page should say so in a line of its
own rather than leave it out.
