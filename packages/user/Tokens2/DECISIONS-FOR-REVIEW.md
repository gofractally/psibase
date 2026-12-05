# tokens2: choices made without the owner's explicit decision

For review. Each: the question, what was chosen, the alternative, why, where it shows, and
how hard it is to reverse. What the owner decided himself is in gofractally/psibase#2404 and
in `ONE-TRANSFER-DESIGN.md` marked **owner**, and is not repeated here.

"Reverse" is one of: **small** (one function and its tests), **medium** (the rule and the
callers' use of it), **large** (the storage layout or every caller).

## The row and its settings

1. **Two bytes of settings, `terms` and `orders`.** Chosen: `terms` (fixed when the row
   opens: the two withdraw bits, strangers' deposits, reject, keep at zero, all or nothing)
   and `orders` (changeable: the two standing orders, frozen). Alternative: one byte.
   Why: there are nine settings; and "fixed at opening" against "changed by one named
   party" is a real line. Shows: every row on the wallet's address list. Reverse: large.
2. **Accept is the strangers'-deposit bit on an own balance; reject is a bit of its own;
   neither is ask.** Alternative: a separate state field. Why: one meaning for "a
   stranger's deposit lands" on every address. Shows: Settings, and any payment. Reverse:
   medium.
3. **No balance row means ask; there is no per-account default across tokens.**
   Alternative: a per-account setting row. Why: the owner's principle (an account holds a
   token only by its own act); a default would be a way to hold without accepting. Shows:
   the first payment to the second account is held. Reverse: medium.
4. **A row is kept at zero while it is frozen or carries a standing order; a waiting
   transfer's temporary escrow goes when it is taken whatever its orders.** Alternative: an
   order does not keep a row (then an escrow set up before funding would vanish), or it
   always does (then every proven waiting transfer leaves a dead row). Why: the owner's
   "set up a new escrow before funding it" needs the first; "rows nobody reads again are
   not kept" needs the exception. Shows: an escrow set up empty stays listed. Reverse:
   small.
5. **An escrow its trustee opens with no offer has both withdraw bits and may be drawn on
   in part.** It was "whole only" before; the owner's polarity (all-or-nothing is a bit
   that is set) makes "any part" the natural default. Reverse: small.
6. **An offer, and terms given to `setOrder`, must have at least one withdraw bit.**
   Alternative: allow "none" (the owner listed "either direction, both, or none", with
   retired as the example of none). Why: funds nobody can take are retired funds the
   token's totals would not count. Reverse: small.

## The issuer

7. **(REPLACED by the owner's decision of 6 December and entry 54: the issuer is the account that created the token; there is no NFT.)** **The token row names the issuer, written when `nft` says the NFT was taken or burned.**
   (The coordinator's steer.) Alternative: ask `nft` on every issuer's act. Why: no call to
   `nft` on mint, burn, freeze or an issuer's transfer. Risk: it relies on `nft` telling
   this service of every move, as the list of who controls which token already does.
   Shows: mint and burn. Reverse: small.
8. **(REPLACED, entry 56: there is no "no issuer" state.)** **A token whose NFT was burned has no issuer:** nothing is minted (as before), nothing
   can be retired into (new: burn fails), nothing frozen, no issuer's right. Alternative:
   keep the last issuer for the retired address. Reverse: small.
9. **Two settings deny the issuer's rights, each for good:** `unrecallable` (no transfer by
   the issuer's right, and a freeze then binds it like anyone) and `unfreezable` (no new
   freeze; unfreezing stays possible). Alternative: one setting for both. Why: a holder may
   rely on one without the other. Shows: the issuer's page. Reverse: small.
10. **No kind of address is exempt from the issuer's rights.** So a network's billing token
    should be one whose issuer gave them up; today the network token's issuer (`genesis`)
    has not, and nothing in `genesis` freezes or takes. Alternative: exempt some kind. Why:
    an exemption by kind is a shelter anyone could use. Reverse: small.
11. **The issuer's rights do not override an account's accept / ask / reject on its own
    balance:** the issuer's payment to a balance lands, waits or is refused like anybody's.
    Its right to deposit applies to escrows (the strangers'-deposit bit and the freeze).
    Why: that setting is the account's consent to holding the token. Reverse: small.
12. **(REPLACED, entry 58: an account that has not accepted cannot be frozen.)** **The issuer may freeze an account's balance that has no row, which makes the row
    (frozen, empty).** This is another's act making a balance row. Alternative: an unopened
    balance cannot be frozen. Why: otherwise an account could not be frozen before it is
    first paid. Shows: freeze on the issuer's page. Reverse: small.
13. **An escrow that is not open cannot be frozen** (it has no terms yet); the issuer
    freezes it once it exists. Reverse: small.
14. **The issuer has no standing-order bit**; it asks for proof on its own transfers.

## Proof and the set-up action

15. **A transfer's flags are PROVE (1) and WAIT (2) only; they change no row.** (The
    coordinator's reading of "a dedicated action for setting standing order bits".) So the
    earlier question, whether a setting or a clearing transfer is itself proven, does not
    arise. Reverse: small.
16. **`requireAck` is the flag WAIT.** Alternative: keep a separate argument. Reverse:
    small, but every caller's call changes.
17. **`setOrder(token, address, on, terms?)` is the one action:** it sets or clears the
    caller's own order; for an absent row it opens the row for its trustee, with the terms
    given, else the trustee's offer for the kind, else both withdraw bits. Alternative: a
    separate "open" action; or no terms argument (terms only from the offer). Why: the
    owner's "this is how you would setup a new escrow account before funding it" in one
    action, and the same row as a first deposit under the offer would make. Shows: "set up
    an escrow". Reverse: small.
18. **`setOrder` does not open a waiting transfer's escrow.** The sender who wants the
    acceptance proven sends the transfer and then `setOrder` for the escrow it made, in one
    transaction. Why: that escrow's tag is made from the transaction and the transfer.
    Reverse: small.
19. **Clearing an order where there is no row is nothing** (not an error). Reverse: small.
20. **The merkle event is named `proven`** (a service's events share one namespace with
    its history event `transferred`) and carries the history event's columns less the
    flags. Reverse: small.

## Who creates a row

21. **(MOOT, entry 57: an own balance is never removed, so the sender's row is always there.)** **A refusal returns the funds to the sender's own balance and makes that row if the
    send had emptied it.** This is another's act making a balance row. Alternative: the
    refusal fails and only the sender can take the transfer back. Why: a receiver must be
    able to decline; the funds return to where the sender's own act took them from. Shows:
    decline a held payment. Reverse: small.
22. **A deposit by a beneficiary into an escrow always lands** (the owner: with the
    third-party bit off, "only the trustee and the beneficiary" move funds in). There was a
    separate "deposits land" bit before. Reverse: small.
23. **A stranger's deposit into an escrow the beneficiary could withdraw is refused when the
    beneficiary rejects the token** (kept from before; one more get on that path). Reverse:
    small.
24. **Nothing is deposited into unissued:** a burn is permanent. Reverse: small.

## Events, totals, layout

25. **The transfer events carry `by`, the account whose act it was.** Why: a holder could
    not otherwise tell the issuer's taking from its own transfer. Reverse: small.
26. **The two events of a waiting transfer are linked by the temporary escrow's address**
    (destination of the first, source of the second), not by an id of their own. Reverse:
    small.
27. **Two transfers alike in everything within one transaction share one waiting escrow**
    (two sending events, one row of the sum), as before. Reverse: small.
28. **Per-account totals are stored nowhere.** The query returns an account's rows a page
    (100) at a time and the view sums them and keeps the sum current from events. Exact
    where an account's lists fit a page; "and more" beyond, so a trustee of thousands has
    no exact total until the indexer of #2405. Alternative: totals in the write-only
    database (not possible there: a total needs a read). Reverse: medium.
29. **Unissued and retired are the token row's numbers, named `{issuer, issuer, kind}`**;
    (the NFT clause is REPLACED: the issuer never changes, entry 54). Reverse: medium.
30. **The by-trustee list is a display index in the write-only database**, written only
    when a row with trustee ≠ beneficiary is made or removed. Reverse: medium.
31. **The address row's value repeats its key** (the standard table form: 47 bytes with
    the key fields, of which amount, terms and orders are 10). Alternative: a hand-written
    key and a 10-byte value. Why: the standard table tooling (tests, queries) reads it.
    Reverse: medium.
32. **Kinds 2 and 3 are unissued and retired** (the old kind 2, fuel, is gone); 4 to 15
    are reserved.
33. **(REPLACED, entry 65: every transfer reads the token's record and says "token not found".)** **Errors:** a transfer of a token that does not exist says "insufficient balance" (a
    party) or "not authorized" (a stranger); the token row is not read to say "token not
    found". `setState`, `setOffer`, `setOrder` opening a row, mint, burn and `freeze` still
    read it and say so.

## Billing (VirtualServer) and sign-up

34. **Fuel is `{vserver, account, kind 31}` (first free + 15) in the network's token**,
    under vserver's standing offer: the trustee withdraws, anyone deposits, kept at zero,
    the beneficiary does not withdraw. Why the last: prepaid resources are not taken back,
    and then a stranger's deposit cannot be refused by an account that rejects the token.
35. **The check before the run is vserver's own get of that row, made with vserver's
    privilege.** The platform does not let a service open another service's tables (the
    `db` service refuses it); vserver is a privileged system service and opens the token
    service's table natively, for rows of addresses it is the trustee of only
    (`VirtualServer/service/src/fuel.rs`, `balance`). Alternative: keep asking the token
    service (`getEscrow`): one more entry into it per transaction, and no privilege used.
    Why: the coordinator asked for a read of one row and not an action; it is what brings
    billing to one entry per transaction. The layout it reads is the token service's and
    is not checked across packages at build time; billing's chain tests hold it. Shows:
    every transaction. Reverse: small (one function).
36. **`genesis.welcome` accepts the network token as the new account** (now by `accept`, then `setState`: entry 62; it called
    `setState(accept)` as the account) before paying its welcome balance, as it did before.
    Under the principle this is the network's service accepting the issuer's terms for the
    account. Alternative: the welcome balance is held until the account claims it.
    Reverse: small (one line), with the wallet then showing a payment to claim at sign-up.
37. **The differential test's baseline is re-pinned in the commit after the billing
    change**, since a commit cannot name its own hash.

## Not built

38. **The withdraw delay** (design only, in `ONE-TRANSFER-DESIGN.md`), with its own list of
    points to confirm.
39. **Draw permissions (#2333)** are not addresses and are not built.

## Found while building

40. **A transaction that emitted a merkle event failed on a network that bills**
    ("resource billing attempted during end-of-tx settlement"): the event indexer stores
    the block's merkle tree after the transaction is settled, and the tree had grown.
    Nothing emitted merkle events before, so nothing hit it. Chosen: `Transact` makes that
    one write a system write (`saveEventMerkleRoot`, a `SystemWriteGuard`), so a merkle
    event's bytes in the block's tree are billed to nobody. Alternative: bill them before
    settlement, which needs the indexer's design (#2405, section 8: "merkle events get their
    own billing"). This is a change to `Transact`, consensus code outside this package: for
    review by itself. Shows: any proven transfer in the demo. Reverse: small.
41. **Mint and burn cost 5 gets, 4 puts and 2 removes, as before, where the rule needs 2
    and 2:** the token row's table has two more indexes and the table library rewrites both
    on every put. Chosen: left as it is. Alternative: the token's three totals in a row of
    their own. Reverse: n/a (not done).
42. **The display index's entry (86 bytes) is not charged at all.** (Corrected after the
    review: this said "charged and not refunded".) The display index is in the write-only
    database, which the billing service does not bill (`useDiskSys` returns for it); the
    chain test's trace shows the bytes written, not a charge. What a merkle event should
    cost its sender, and what the write-only database should, is #2405's to say, which
    gives merkle events their own billing.
43. **`init_billing` accepts the billing token as vserver** (`setState`), which opens
    vserver's own balance row and keeps it at zero: settlement may allocate nothing and
    needs the row to be there. Reverse: small.
44. **(GONE: with no NFT the model-vs-chain test leaves nothing out.)** **The model-vs-chain test leaves out tokens created by the chain's own service
    accounts** (they take NFTs by hand, the model's accounts do not).

## From the review of 16c1b1bbe

45. **B1, fixed. The billing token's issuer could halt the chain for good**: freezing
    `{vserver, vserver}` failed every settlement, the unfreeze among them, and PSI's issuer
    (`genesis`) had both rights. Now `genesis.create_token` sets `unrecallable` and
    `unfreezable` on the network's token, and `init_billing` refuses a token whose issuer
    kept either. (The new tests were written with the fix and were not run against the
    code before it; before it nothing checked the token's settings.) Tests:
    `billing_takes_only_a_token_whose_issuer_gave_up_freezing_and_taking` (VirtualServer),
    and Genesis's boot test. This replaces decision 10's "should be": it is enforced.
    Consequence for the demo: on PSI nobody can freeze or take; the issuer's freeze and
    take are shown on a token the user issues.
46. **B2, fixed. A trustee could open a row on terms its public offer denies** and take a
    depositor's funds. Chosen: where the trustee offers the kind, terms given to `setOrder`
    must equal the offer's (a trustee that wants other terms uses another kind, or changes
    its public offer first). Before the fix the test's first line returned Ok where it
    expects "no such escrow terms". Test:
    `an_escrow_is_not_set_up_on_terms_its_trustees_offer_denies`. Corrects decision 17.
    **The remainder, built for the owner to choose (the reviewer holds landing on this
    choice):** the trustee withdraws its offer, sets the row up on other terms, and
    publishes the offer again; the public offer then says one thing and the row another,
    and a deposit lands on the row's terms. Built: an action `deposit(.., flags, terms)`,
    which is `transfer` stating the terms the depositor expects; where the destination is
    an escrow in somebody else's namespace it is refused ("the address's terms are not the
    terms the depositor expects") unless the row's terms, or those it would open with
    under the offer, are exactly those. `transfer` is unchanged (it states nothing and
    gets whatever the row has), so no existing caller changes; a transfer into the
    sender's own namespace, to an own balance or to retired ignores it. It is a separate
    action and not a trailing argument of `transfer`: the typed callers (Rust, C++) would
    all have had to change for an argument. The wallet's own deposit (`transfer.deposit`
    for the signed-in user) sends it with the terms its plugin reads when the user presses
    (the row's, else the offer: the same read its pages show the terms from). Not done:
    carrying the byte from the page's render to the press (a change to the plugin's
    interface), and `deposit-for` (somebody else's escrow, which the user cannot read).
    Test: `a_deposit_that_states_its_terms_is_refused_where_the_rows_differ`; in that test
    the plain transfer after the same sequence still lands and the trustee takes it, which
    is the state before. **Alternative:** the trustee is the custodian and is trusted with
    what it holds; no expected terms. **To reverse:** delete the `deposit` action and the
    one clause in `arrive` (and the plugin goes back to `transfer`).
47. **R1 to R6, done.** The declared layout of an address row is held to the service's by a
    test in this package (`the_declared_layout_of_an_address_row_is_this_services`: table
    number, key, bytes, and `getEscrow`). Billing's privileged read refuses, in release
    too, an address it is not the trustee of. The check before the run and settlement
    agree about a frozen fuel row because none can exist on a billing token (B1), and a
    test holds that the freeze is refused. A payer's own standing order on its fuel, main
    or reserve, settles (`a_payer_with_a_standing_order_on_its_fuel_is_settled`).
    `Transact`'s system write for the merkle tree has a budget of 4,096 bytes where it had
    none, and a transaction with no merkle event writes nothing under it. The differential
    test fails where it skipped when `VSERVER_BASELINE_REQUIRED=1`, and its header says
    what #2404 changed in the billing of one transaction, since it now compares the branch
    with itself. Its baseline is re-pinned once more: `init_billing` and the privileged
    read changed.
48. **Kinds 4 to 15 are refused** in an address and in an offer (they were only said to be
    reserved).
49. **(REMOVED, entry 56: a token always has its issuer.)** **A freeze binds nobody once the token has no issuer** (its NFT was burned): nobody
    could unfreeze, so funds would be stranded. One clause in the rule (`freeze_binds`).
    The alternative, refusing to burn the NFT while any row is frozen, needs a count of
    frozen rows. Corrects decision 8.
50. **The issuer moving funds from `{X, B, k}` to X's own balance lands whatever X says of
    the token** (kept, stated): they are funds X held as trustee coming back to X, the same
    clause as a refusal. An issuer that wanted to force a token on an account that rejects
    it would first have to get that account to hold some as a trustee.
51. **The wallet's history listed the billing service's charges** ("Paid from your fuel"),
    which is what the wallet e2e's count of 32 for 30 was: the query's filter compared the
    kind with a number given as a parameter, which is text to the events reader and equals
    no number. The kind is now written into the condition. Held by the chain test of the
    history (written with the fix; the fault itself was seen in the browser run).
52. **The sign-up service's two pages logged a content-policy violation on every load**
    (their own empty icon, `data:,`, against `default-src 'none'`): their policy now allows
    `img-src data:`. A change to `x-signup`, outside this package.

53. **R4 found a fault, fixed where it belongs, in the events service.** The chain's
    first merkle event, if a settlement emitted it, made the row that numbers merkle
    events, where nothing may be allocated, and the transaction failed. A payer with a
    standing order on its fuel made exactly that happen. `Events::init` now makes every
    row a first emit would make (the number of the next merkle event and of the next
    history event; the merkle tree's row it made already). The test in t-Events failed
    before the fix at "the row is there after init". (A first attempt worked around it in
    billing, by having `init_billing` emit a merkle event of its own; that is removed: a
    spurious provable event is not wanted.) Billing's test of a payer with a standing
    order on its fuel, on a chain whose first merkle event is that settlement, passes
    with the workaround gone. A change to `events`, outside this package.

## Acceptance, the issuer as an account, the issuer's say, the right to read (5 and 6 December)

The owner's own decisions here (recorded in #2404 and in `ONE-TRANSFER-DESIGN.md`, not
choices of this file): acceptance is a separate act with its own event and a callback to
the issuer, who can accept or reject an account in advance; the issuer is an account, not
an NFT; the issuer is the account that created the token, for good, because the token's
terms are that account's service and its site; ownership of the issuer account is its auth
service's business; whether the issuer reads all balances and events is a setting of the
token's registration and cannot be changed; every transfer reads the token's record; a
token can proxy its actions to its issuer (restored from #2325 section 11); an issuer can
cancel an issuance. What follows are the choices made in building and designing them.

54. **No NFT anywhere in tokens2.** The token row has no `nft`; `nftMoved`, the `Owned`
    table, the `OwnedSet` event and the query `ownedTokens` are gone; "tokens I issue" is a
    write-only list (issuer, token) written once at `create` (query `issuedTokens`).
    Alternative: an objective index by issuer on the token row. Why: nothing reads it but
    queries. The `nft` service's notify mask, built for tokens2, is left in `nft` and
    still used by `symbol`. Shows: the issuer's page. Reverse: medium.
55. **`create(precision, max_issued)` stays, and `createWith(precision, max_issued,
    settings)` is new**, taking the settings a token starts with. Alternative: one
    `create` with a third argument (every typed caller changes). Why: the right to read
    must be given at creation and nowhere else. Shows: "create a token". Reverse: small.
56. **No renounce and no "no issuer" state.** An issuer gives rights up one by one
    (`unrecallable`, `unfreezable`, `open-to-all`) and stops minting by not minting.
    WHAT EXISTS: nothing lowers `max_issued`; so an issuer cannot prove it will mint no
    more. Alternative: an irreversible "mints no more" setting, or `renounce`. With no such
    state, "frozen bits stop binding with no issuer" (49) and "burn with no issuer goes to
    `{tokens, tokens, retired}`" are removed. Reverse: small.
57. **The balance row is the record of acceptance and is never removed** (it was removed
    when empty and "ask"). Alternative: a separate Accepted table (one more read on every
    landing transfer). Cost: one row per (account, token) accepted, kept at zero for good,
    paid by the account that accepted. Shows: an emptied balance stays listed at 0.
    Reverse: medium.
58. **An account that has not accepted a token:** what is sent to its balance is held
    under the sender, WHOEVER sends it (the issuer by its right too: it is then held
    under the issuer); its claim is refused; `setState`, `setOffer`, `setOrder` opening a
    row and a transfer opening an escrow in its namespace are refused; the issuer's
    freeze of its balance is refused ("the account has not accepted this token"). It can
    be the BENEFICIARY of what another account holds (fuel). Reverse: small each.
59. **`Accepted` is told to the account, and to the issuer only where the token lets its
    issuer see all** (the design first said "public"). Why: the chain's content is private
    by default. It is stored as history (`accepted`), indexed by token and by account.
    NOT VERIFIED on a chain: that the stored `accepted` event is read back (the chain test
    checks the live event's audience only). Reverse: small.
60. **`setState` no longer reads the token row** (1 get, 1 put): it is set on the balance
    row, which exists only if the account accepted an existing token. So `setState` of a
    token that does not exist says "the account has not accepted this token". Reverse:
    small.
61. **The issuer's say (to become the proxy of `accept`):** records in a `Holder` table by
    `setHolder(token, account, 0 | 1 | 2)`; UI event `HolderSet` to the account and the
    issuer (event number 9, which `OwnedSet` had); with `approves-holders` off anyone
    accepts unless rejected in advance; on, approved in advance or the one call
    `holderAsks(token, account)` to the issuer's account, the balance row written after
    it returns; a plain-account issuer runs an allow-list (the call cannot be made: the
    refusal's text is then the node's, not this service's). `open-to-all` is irreversible:
    recorded rejections stop binding and `setHolder` only takes records away (one action
    cannot sweep a table, so the issuer removes them one by one, or leaves them).
    Alternative for the last: rejections bind for ever. `setHolder` needs the account to
    exist. NOT VERIFIED on a chain: an issuer that IS a service answering `holderAsks`
    (tested in the core with a mock; on the chain only the plain-account issuer).
    Shows: the issuer's holder screen, the wallet's accept step. Reverse: small.
62. **Callers:** `genesis.welcome` and the boot's treasury payment call `accept` then
    `setState` as the account; `init_billing` and `Invite::openDeposits` call `accept`
    before their offers; `symbol` asks `getToken(token).issuer` where it asked `nft`.
    Reverse: small.
63. **The issuer's right to read (`issuer-sees-all`, 16):** given by `createWith` or
    never; `setTokenConf` refuses index 4 both ways ("this setting is fixed when the token
    is created"). To confirm: it cannot even be given up later (his word: non-revokable).
    Set: `getBalance`, `getEscrow` and the query `address` answer the issuer for any
    address; queries `holders` (from a write-only list (token, account) written at
    acceptance) and `tokenHistory`; the issuer is in the audience of the token's
    `Accepted` and `Transferred` events. Clear: none of those; `holders` lists own
    balances only (escrows are reached through `address` or the trustee's own list).
    An issuer with it clear still learns a balance by trying to take it, while it kept
    that right. PSI on the demo: clear. Shows: the accept step ("the issuer can see your
    balance and transfers" / "cannot"), the issuer's page. Reverse: medium.
64. **The issuer of a token that sees all is in the audience of its live transfer
    events.** (For some hours this was decided the other way, to keep the token row off
    the transfer path; the owner's decision that every transfer reads the token's record
    made it free, and it replaces that.) Reverse: small.
65. **Every transfer reads the token's record** (the owner's decision; it replaces this
    file's entry 33 and the brief's "the transfer path must not gain a read"). A landing
    transfer is 3 gets, 2 puts (was 2, 2); "token not found" again for a token that does
    not exist. The record is read once per action. **Recommended, not built:** `issued`
    and `retired` in a second row keyed by the token, so that the record every transfer
    reads is never rewritten by a mint or a burn and those become 3 gets, 2 puts with no
    index rewrite (entry 41). Reverse: n/a.
66. **The override design was missing from the first version of `ONE-TRANSFER-DESIGN.md`**
    and was restored from #2325 section 11 on the owner's instruction (section "Issuer
    overrides": designed, not built). Its choices to confirm are listed in the section:
    the issuer account is the target (no policy name); four proxy bits (transfer, accept,
    set-up, read) in two bytes, `proxies` and `may_proxy`; the handler chooses abort /
    continue / handled; the built-in reached by the handler's RE-ENTRANT call (the owner's rule: only a call
    by the issuer made while its handler is being asked skips the proxy; an in-memory mark
    per token on the call stack), which runs as the issuer with its built-in rights and no
    more, beside "continue", which runs it for the original sender; `issuerEvent` marked 0x80 and never a
    merkle event; `may_proxy` given at registration and only shrinking; `approves-holders`
    and `open-to-all` become the `ACCEPT` bit; the billing token must have `may_proxy` 0.
67. **Cancelling an issuance** (section of that name: designed, not built): `uncancellable`
    as a third irreversible setting; `cancel(token, days 0..30)`; no tombstone (numbers
    come from a counter that only grows); `sweep` names its rows; the record goes when
    issued − retired is 0; the sweeper is refunded by billing's existing rule (the
    transaction's payer is credited for freed bytes, less the 50% fee share: read from the
    code, not tested).
68. **Wallet and plugin** (built by a sub-agent of this work; its own choices are listed
    in the final report of this change and are to be added here when its work is
    reviewed).

### From the review, not fixed

- The page-to-press carrying of the terms a deposit states (46).
- Mint and burn's cost (41).
