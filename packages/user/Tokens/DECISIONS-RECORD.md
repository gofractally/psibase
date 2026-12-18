# tokens: choices made without the owner's explicit decision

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
    should be one whose issuer gave them up. (Enforced since: entry 45. The network token's
    issuer is the account `psi` now; it was `genesis`.) Alternative: exempt some kind. Why:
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
    Reverse: small. (Since entry 117 the tag is the transfer's number: a service that sends
    the transfer has it as the action's answer; a signed transaction still cannot name it
    beforehand.)
19. **Clearing an order where there is no row is nothing** (not an error). Reverse: small.
    (Since entry 125: unless the trustee states terms, which opens the row empty.)
20. **The merkle event is named `proven`** (a service's events share one namespace with
    its history event `transferred`) and carries the history event's columns less the
    flags. Reverse: small. (The history event is gone since entry 118; the name stays.)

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
36. **REVERSED on 6 December 2026, by the owner. `genesis.welcome` accepts nothing for
    the new account, and its welcome balance WAITS.**
    *What stood here:* "`genesis.welcome` accepts the network token as the new account
    (by `accept`, then `setState`: entry 62) before paying its welcome balance. Under the
    principle this is the network's service accepting the issuer's terms for the account.
    Alternative: the welcome balance is held until the account claims it."
    *Why it was wrong,* in the owner's words, from his own new account on the demo chain:
    "how did I get any PSI *before* I agreed to its terms? … my balances would be 0, my
    beneficiary interests would be in trustee: genesis, beneficiary: newuser, amount 100
    PSI". It broke the rule's first principle: nothing lands in an account's own balance
    without that account's act, and holding a token means having accepted its issuer's
    terms. An acceptance made AS the account by another service is not the account's.
    *What is built now* (`Genesis/service/src/lib.rs`, `welcome`): no `accept`, no
    `setState`. The 100 PSI is one transfer from genesis's balance to the account's own
    balance with the flag `WAIT` and the memo "Welcome": it sits at `{genesis, account,
    waiting, tag}` on the waiting terms (either party takes the whole of it). The
    account's own PSI is 0 and it has no balance row until it accepts PSI (the issuer's
    terms page, then `https://genesis.<network>/token/psi/terms` and now
    `https://psi.<network>/token/psi/terms`, or the wallet's accept step)
    and claims the payment by its own transfer. `WAIT` is set so that a welcome never
    lands by itself, whatever the account has set (a second welcome to an account that
    takes PSI in automatically waits too). Fuel is as it was: `{vserver, account, 31}`,
    held by vserver, which by the owner's decision 31 needs no acceptance by the
    beneficiary; a new account sends billed transactions from its first minute, the one
    that accepts PSI among them. The sponsor's accounting is unchanged (the payment has
    left genesis's balance, so `get_remaining` falls by the same amount).
    *Held by:* Genesis `a_new_account_is_funded_and_can_act`; the wallet's
    `waitingToClaim` tests; browser steps `wallet.mjs` 0c and 0d, `terms.mjs` T3.
    *Left as they are, and why:* the boot's treasury payment still accepts the network's token as the
    first producer (entry 62): the producers and `root` are the network's own accounts,
    set up by the boot before anybody exists. `init_billing` (vserver), `Invite::
    openDeposits`, the exchange's `list_token` and the escrow accept
    for THEMSELVES, which is right. (The symbol service stood in this list; it is removed.)
    *Open question (not built):* genesis is the trustee of every unclaimed welcome row,
    and the rule lets a waiting transfer's sender take it back, whole, at any time until
    it is claimed. No action of genesis does. Whether the network should take back
    welcomes never claimed (after how long, by whose act: a producer's, anyone's after a
    time, never) is the owner's to decide; until then each unclaimed sign-up is one row
    in genesis's namespace, paid for by genesis as its writer, and 100 PSI out of the
    funds for new accounts.
    Reverse: small (the transfer's destination and two calls).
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
    `{vserver, vserver}` failed every settlement, the unfreeze among them, and the network token's issuer
    (`genesis` then; the account `psi` now) had both rights. Now `genesis.create_token` sets `unrecallable` and
    `unfreezable` on the network's token, and `init_billing` refuses a token whose issuer
    kept either. (The new tests were written with the fix and were not run against the
    code before it; before it nothing checked the token's settings.) Tests:
    `billing_takes_only_a_token_whose_issuer_gave_up_freezing_and_taking` (VirtualServer),
    and Genesis's boot test. This replaces decision 10's "should be": it is enforced.
    Consequence for the demo: on the network's token nobody can freeze or take; the issuer's freeze and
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
    **AMENDED (owner, 6 December): the separate `deposit` action is GONE.** His words:
    "yes, fold it into transfer, delete deposit, and if it is a single byte, don't make
    it optional just make the default value (0) the expected behavior." There is one
    `transfer`, with a plain byte `terms`: 0 states nothing (the ordinary behaviour),
    non-zero is refused unless the destination escrow's terms equal it, and it is not
    looked at for the sender's own namespace, an own balance or retired, as the deleted
    action did. Every typed caller changed (there are no existing chains); billing passes
    0; the wallet's deposit into somebody else's escrow passes the terms it showed. The
    base action of the group is `baseTransfer` alone. See entry 69. What remains his to
    choose: whether a transfer into ANOTHER trustee's escrow must state terms.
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

54. **No NFT anywhere in tokens.** The token row has no `nft`; `nftMoved`, the `Owned`
    table, the `OwnedSet` event and the query `ownedTokens` are gone; "tokens I issue" is a
    write-only list (issuer, token) written once at `create` (query `issuedTokens`).
    Alternative: an objective index by issuer on the token row. Why: nothing reads it but
    queries. The `nft` service's notify mask, built for tokens, is left in `nft`
    (`symbol`, which used it, is removed). Shows: the issuer's page. Reverse: medium.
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
    by default. (It was also stored as the history event `accepted`, indexed by token and
    by account; that event, its indexes and the query `accepted` are removed: entry 109.)
    Reverse: small.
60. **`setState` no longer reads the token row** (1 get, 1 put): it is set on the balance
    row, which exists only if the account accepted an existing token. So `setState` of a
    token that does not exist says "the account has not accepted this token". Reverse:
    small.
61. **The issuer's say (to become the proxy of `accept`):** records in a `Holder` table by
    `allowHolder`, `denyHolder` and `forgetHolder` (three actions since 17 December, entry
    100; one action `setHolder(token, account, 0 | 1 | 2)` before); UI event `HolderSet` to the account and the
    issuer (event number 9, which `OwnedSet` had); with `approves-holders` off anyone
    accepts unless rejected in advance; on, approved in advance or the one call
    `holderAsks(token, account)` to the issuer's account, the balance row written after
    it returns; a plain-account issuer runs an allow-list (the call cannot be made: the
    refusal's text is then the node's, not this service's). `open-to-all` is irreversible:
    recorded rejections stop binding and only `forgetHolder` is taken, which takes records away (one action
    cannot sweep a table, so the issuer removes them one by one, or leaves them).
    Alternative for the last: rejections bind for ever. `allowHolder` and `denyHolder` need the account to
    exist. NOT VERIFIED on a chain: an issuer that IS a service answering `holderAsks`
    (tested in the core with a mock; on the chain only the plain-account issuer).
    Shows: the issuer's holder screen, the wallet's accept step. Reverse: small.
    **AMENDED: built as the `ACCEPT` proxy.** `approves-holders` is `ACCEPT` in
    `proxies`, `open-to-all` is `ACCEPT` absent from `may_proxy`, `holderAsks` is
    `onAccept` with the three outcomes: entries 70, 77, 78, 79. The on-chain issuer
    service is one of the example issuers of this branch (`TESTS.md`).
62. **Callers:** the boot's treasury payment calls `accept` then `setState` as the first
    producer; `init_billing` and `Invite::openDeposits` call `accept` before their offers;
    (`symbol`, which asked `getToken(token).issuer` where it had asked `nft`, is removed.) Reverse: small.
    **AMENDED on 6 December 2026: `genesis.welcome` is no longer one of them.** It
    called `accept` then `setState` as the NEW ACCOUNT; the owner reversed that (his
    words and what is built: entry 36). A service accepting for itself stays; a service
    accepting for a user is the fault that was removed. The treasury payment's
    acceptance as the first producer is left: a network's own account, set up at boot.
63. **The issuer's right to read (`issuer-sees-all`, 16):** given by `createWith` or
    never; `setTokenConf` refuses the bit 16 ("this setting is fixed when the token
    is created"; it took an index, 4, and an `enabled` flag before entry 101). To confirm: it cannot even be given up later (his word: non-revokable).
    Set: `getBalance`, `getEscrow` and the query `address` answer the issuer for any
    address; queries `holders` (from a write-only list (token, account) written at
    acceptance) and `tokenHistory`; the issuer is in the audience of the token's
    `Accepted` and `Transferred` events. Clear: none of those; `holders` lists own
    balances only (escrows are reached through `address` or the trustee's own list).
    An issuer with it clear still learns a balance by trying to take it, while it kept
    that right. The network's token on the demo: clear. Shows: the accept step ("the issuer can see your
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
    continue / handled; the built-in reached by separate base actions that only the token's issuer may call
    (`baseTransfer` and one per proxied action; the owner's rule), which run as the issuer
    with its built-in rights and no more, beside "continue", which runs the built-in for the
    original sender; `issuerEvent` marked 0x80 and never a
    merkle event; `may_proxy` given at registration and only shrinking; `approves-holders`
    and `open-to-all` become the `ACCEPT` bit; the billing token must have `may_proxy` 0.
67. **Cancelling an issuance** (section of that name: designed, not built): `uncancellable`
    as a third irreversible setting; `cancel(token, days 0..30)`; no tombstone (numbers
    come from a counter that only grows); `sweep` names its rows; the record goes when
    issued − retired is 0; the sweeper is refunded by billing's existing rule (the
    transaction's payer is credited for freed bytes, less the 50% fee share: read from the
    code, not tested).
    **AMENDED: being built; its choices are entries 81 to 89.** "The record goes when
    issued − retired is 0" stands, as the simpler sound rule of entry 85.
68. **Wallet and plugin: the wallet's own choices** (question; **chosen**; alternative).
    All are in the wallet or the plugins only and are easy to reverse (no stored state
    but (a)'s browser list).
    (a) How the wallet finds a token whose balances its issuer keeps (it is in none of
    the wallet's lists): **it remembers, per user in this browser's `localStorage`, the
    read-proxied tokens the user opened, and shows them on Home under "Balances kept by
    its issuer", asking the balance by address each time**; alternative: reach by link
    only, or a watch list on chain.
    (b) Accepting an own-books token (the token service has no row to say the account
    accepted): **the Accept panel is offered behind the token's details and stays
    offered**; alternative: remember the acceptance locally and hide it.
    (c) Where the proxied sentence appears ("this token is run by its issuer's contract;
    the network guarantees only its interface"): **first of the issuer's rights (accept
    panel, token facts, issuer page) and a one-line note on the token screen**;
    alternative: only at acceptance.
    (d) The rights list is **six sentences in a fixed order**: proxies, take, freeze,
    cancel, holders, sees.
    (e) A plain token's holders line: **"The issuer has no say over who may hold it, for
    good"**; alternative: "gave up choosing", untrue of a token that never could.
    (f) Creating a token that approves holders: **creation only asks for the accept
    group in `may_proxy`; the issuer turns it on afterwards**; alternative: a second
    action in the same transaction (needs the token's number in advance).
    (g) A cancelled token on a holder's screen: **no action but Remove, which sweeps
    that user's own rows of the token, 32 at a time**; alternative: no removal for
    non-issuers in the wallet.
    (h) The cancel form: **the deadline defaults to 30 days; the confirm button reads
    "Holders lose their balances: cancel it"**.
    (i) History of an issuer-reported movement (event flag 128): **a kind `reported`,
    worded "Sent to / Received from X, reported by the issuer's contract"**;
    alternative: a boolean on every activity record.
    (j) The terms a deposit states, in the client plugin: **if the custody read fails
    the deposit states nothing (0) and proceeds**; alternative: refuse the deposit when
    the terms cannot be read (safer; see review item 1).
    (k) The send form for an issuer-kept token: **the "you have X" check uses the
    issuer's answer, and the form says so**; alternative: no client-side check.
    Not built: the terminal view has no screens for set-proxies, cancel or sweep; the
    wallet's sweep does not name offers (no query lists a token's offers) and handles
    the first 32 listed holders per press.

## Proxied tokens, one transfer, cancelling (6 December; being built)

Each entry: the question; **chosen**; the alternative; why; where it shows; how hard to
reverse. The owner's own rules for proxies (the issuer account is the target; every call
of a proxied action is proxied, the issuer's too; abort / continue / handled; the base
actions authenticated only as the issuer; a proxied token keeps full take and freeze;
damage confined to the one token) are his and are in the design, not here.

69. **How does a sender state the terms it expects, now that `deposit` is gone?**
    Chosen (the owner's form): a plain byte `terms` on `transfer`, 0 = nothing stated.
    0 is unambiguous because no row and no offer has the terms 0 (an escrow lets at
    least one party withdraw; only retired has neither and it is not a row); a test
    holds that. Alternative: an optional byte (he refused it). Shows: every caller of
    `transfer`; the handler `onTransfer` is given the byte. Reverse: medium (every
    typed caller).
70. **What does a handler return?** Chosen: `onTransfer`, `onAccept`, `onSetOrder`,
    `onSetOffer` return a bool (false = continue, true = handled); `onRead` returns an
    optional quantity (none = continue). Aborting is the refusal. Alternative: one
    enum for all. Why: the simplest typed form of "an optional result". Shows: every
    issuer service. Reverse: medium (issuers recompile).
71. **One handler for `SET_UP` or two?** Chosen: two, `onSetOrder` and `onSetOffer`,
    under the one bit: the two actions have different arguments. Alternative: a bit
    each. Reverse: small.
72. **Is a proxied transfer checked at all before the issuer is asked?** Chosen: its
    shape is (amount > 0, memo and data limits, data is pjson, known flags, well-formed
    addresses, from ≠ to), before the record is read, the same for every token; so a
    transfer the issuer handles whole has passed them. Alternative: the issuer is
    asked about anything. Why: the uniform interface is what a proxied token promises,
    and error precedence for unproxied tokens stays what the tests pin. Shows: a
    handler never sees a zero amount or an 81-byte memo. Reverse: small.
73. **How does the query service ask a `READ`-proxied token about one address?**
    Chosen: an action `readAs(token, asker, address)` on the token service that only
    its own query service (`r-tokens`) may call; it runs the same read, proxy
    included, for `asker`. Alternative: issuers also trust `r-tokens` as a caller.
    Why: a handler checks one caller, the token service. Reverse: small.
74. **When may a base action be called?** Chosen: only while the group's bit is set in
    `proxies` ("this action of the token is not proxied" otherwise), reading the
    owner's "when the proxy bits are set" as asked-now. Alternative: while the bit is
    in `may_proxy`. Shows: a handler that clears its bit can no longer call the base
    action. Reverse: small (one comparison).
75. **Does a base transfer override an account's accept / ask / reject?** Chosen: no.
    The issuer's authority is over taking (any row of its token, whatever its bits);
    what arrives at an account's OWN balance lands, waits under the issuer or is
    refused as that account set it, and an account that has not accepted has no
    balance to pay into. Alternative: a base transfer lands anywhere. Why: that
    setting is the account's consent to hold the token (entry 50 and design (g) 8).
    Shows: a fee token's handler pays into its own treasury (lands); an airdrop by
    base transfer to a new account waits. Reverse: small.
76. **`issuerEvent`: when, and is it ever proven?** Chosen: issuer only, and only while
    the token proxies `TRANSFER`; emitted as the token service's `Transferred` with
    flags 0x80 (a bit `transfer` refuses from callers), `by` = the issuer, to the
    parties and the issuer; it reads and writes no row, views do not apply it to rows;
    never a merkle event. Alternative: any issuer may emit; provable. Why: the issuer
    of a token whose transfers this service makes must not add movements to its
    history; a proof is of what this service accounted for. Shows: an own-books token
    has history in the wallet and no proofs for a bridge. Reverse: small.
77. **What else must a token that may be proxied keep?** Chosen (the coordinator's
    fold-in, to confirm): besides take and freeze (the owner's), it must be registered
    `issuer-sees-all` and must not be `uncancellable`, at creation and for as long as
    `may_proxy` ≠ 0 (`setTokenConf` refuses: "give up every proxy right first").
    Alternative: only take and freeze. Why: its issuer reads everything through the
    base read anyway, and a token whose books may be elsewhere should stay
    cancellable. Shows: `createWith` refuses other combinations; an issuer that only
    wants to approve holders must also see all. Reverse: small (two bits of one check).
78. **What is a plain `create` token, now that open-to-all is "no `ACCEPT` in
    `may_proxy`"?** Chosen: `create` gives `may_proxy` 0, so the token is open to all
    for good and `allowHolder` and `denyHolder` record nothing for it ("the token is open to all").
    Before, a default token took rejections in advance. Alternative: keep a separate
    setting for advance rejections. Why: one mechanism; a say over holders is a proxy
    right with what it requires (77). Shows: issuers' holder screens only for tokens
    with `ACCEPT` in `may_proxy`. Reverse: medium.
79. **The settings byte renumbered:** `unrecallable` 1, `unfreezable` 2,
    `uncancellable` 4, `issuer-sees-all` 16 (`setTokenConf` takes these bit values since
    entry 101; it took the indexes 0, 1, 2, 4 before); `approves-holders` (was 4) and
    `open-to-all` (was 8) are gone, 8 is refused. No existing chains. Shows:
    `setTokenConf`, the declarations' constants, the wallet. Reverse: small.
80. **The totals row (built; was "recommended" in 65).** `issued` and `retired` are a
    row keyed by the token; the record every transfer reads holds `max_issued` and is
    written only by settings and `cancel`. `getToken` answers both together.
    Alternative: one row, rewritten (with the symbol index it had then) by every mint and burn
    (entry 41). Expected mint / burn: 3 gets, 2 puts (to measure). Reverse: medium
    (layout).
81. **Whom does `cancel` bind?** Chosen: everybody, the issuer and its base actions
    included; only `sweep` works. Alternative: the issuer still moves funds until the
    deadline. Why: his "effectively a permanent freeze of all tokens". Reverse: small.
82. **`setState` reads the token's record again** (2 gets, 1 put; entry 60 had it at
    1): a cancelled token takes no action from anybody, and that mark is in the
    record. Alternative: let `setState` through on a cancelled token (harmless) and
    keep 1 get. Reverse: small.
83. **What still answers on a cancelled token:** `getToken` (with the mark and the
    deadline), `getBalance` / `getEscrow` (the wallet shows what is to be removed).
    (`setSymbol(token, none)` was a third, with an open point about the symbol service's
    own row; both went with the symbol service.) Reverse: small.
84. **What `sweep` takes:** a list of at most 32 items, each named by the caller: a
    row by its address, an offer by trustee and kind, a holder record by account, or
    the record. An item that is not there is skipped (two sweepers may race). By the
    issuer from the cancel, by anyone from the deadline. Alternative: ranging over
    the tables (an action never does). Reverse: small.
85. **When does the record go, and what of what is left?** Chosen, the simpler sound
    rule (the coordinator confirmed it for the owner's review): the record goes when
    no funds are left (`issued` = `retired`); a number at or below `last_token` with
    no record is a finished cancelled token, and anything still stored under it (rows
    that hold nothing, offers, holder records) is swept by anyone at any time.
    Alternative: "the record goes last", exact, which needs a count of rows, offers
    and holder records per token, written on every transfer that opens or removes a
    row (a get and a put on the send of a waiting transfer and on its claim). Why: no
    counter on the transfer path, and nothing can be stranded. Reverse: medium.
86. **Sweeping a row lowers `issued` by what it held**, so the token's sum (rows =
    issued − retired) holds while it is swept, and "no funds left" is one comparison.
    Alternative: a separate "swept" total. Reverse: small.
87. **No tombstone.** Numbers come from a counter that only grows; after the record
    is gone `getToken` says there is no such token. Alternative: a one-byte record
    kept for ever. Reverse: small.
88. **What a sweeper is paid** is billing's rule, and today it is nothing: the freed
    bytes go to the pool of the accounts that paid for disk, and the sweeper pays its
    transaction (`VirtualServer`:
    `whoever_sweeps_a_cancelled_token_is_not_credited_rows_it_did_not_pay_for`). It
    replaced a credit of the freed bytes less billing's half. Whether sweeping should
    be rewarded is review item 9. Reverse: n/a here (billing's).
89. **An issuer account with no service** cannot be called: a proxied action of its
    token is refused with the node's message (in the model: "the issuer has not
    approved this account" for `accept`, "the issuer's service refused" otherwise).
    Reverse: n/a.

90. **A trustee's own sub-account reads as the trustee** (the owner: the escrow
    service's "query engine needs the ability to read all events where EC is trustee").
    **Chosen:** in the one read rule a sender whose parent is the address's TRUSTEE is
    answered (`getEscrow`, `getBalance`); the query service has two read-only actions,
    `heldBy` and `eventsOf`, for a sender that is the trustee or its sub-account.
    (`eventsOf` is replaced by `transfersOf` and `transfersIn`: entry 122.)
    Alternative: the same for the beneficiary's sub-accounts (the line could give it at
    no cost; not given, since his sentence names the trustee: to confirm), or a general
    delegation of read rights. Why: nothing new stored, the action service's memory
    untouched, and it rests only on "an account creates its own sub-accounts" (the
    accounts service checks it; the events service already depends on it). Where it
    shows: `core/src/actions.rs` (`read_as`), `query-service/src/lib.rs`; the chain
    test `a_trustees_own_query_service_reads_its_rows_and_their_stored_transfers` with
    the test trustee `ti-hold` and its query service. Reverse: easy (remove the
    actions; one line in the read rule).

91. **A trustee's opening transfer states the terms** (the owner's decision of 6
    December, arising from gofractally/psibase#2410: "Yes"). Where the sender is the
    trustee of the destination, the row does not exist and the trustee offers nothing
    for the kind, a non-zero `terms` byte is what the row OPENS with (checked as
    `setOrder`'s terms). **Chosen with it:** the byte has one reading for everybody,
    so on a row that exists the trustee's stated terms are an expectation that must
    equal the row's (before, they were not looked at in the sender's own namespace),
    and under its own standing offer the trustee's stated terms must equal the
    offer's (entry 46's rule, by the same check). Alternative: keep ignoring the byte
    for the trustee on existing rows. Why: one meaning; a contract's mistake is
    refused, not silently ignored. Where it shows: `core/src/actions.rs` (`arrive`),
    `proxies::a_trustees_opening_transfer_states_the_terms_and_a_read_answers_the_row`,
    the chain test `a_trustee_opens_an_escrow_on_stated_terms_and_reads_back_the_row`.
    Reverse: easy.
92. **The read action answers the row** (the owner's decision of 6 December, arising
    from #2410): `getEscrow`, `baseGetEscrow`, `readAs` return amount, terms, orders
    and whether a row exists. **Chosen with it:** `getBalance` keeps answering the
    amount alone (alternative: the same shape; it has many callers that want a
    number, and `getEscrow` of the own address gives the row); an issuer's `onRead`
    answers in the same shape (alternative: the amount only, with terms 0: then a
    contract could not check an own-books token's row). Reverse: easy; it changes a
    return type, so every caller with it.

93. **The plugin's `transfer.set-aside`** (for #2410: another app's plugin has the user
    fund an escrow of the user's own in the same transaction as that app's action,
    since a plugin adds only its own service's actions). **Chosen:** it takes
    `terms: option<escrow-terms>` (the named settings, not a byte): the trustee's
    opening transfer can now state the terms the row opens with (91), and an escrow
    contract wants "only the trustee withdraws" or "all or nothing" from the first
    transfer; none states nothing. Alternative: no terms parameter (always 0). Trust:
    `authorized(High)` like `send` and `deposit`, no app exempt. **What the prompt
    reads today** is the permissions app's generic one ("The <caller> app wants to
    use the tokens app on behalf of <user>", with the trust level): it names the
    asking app and the user, NOT the amount, the token or the beneficiary; a prompt
    that names them does not exist for any of this plugin's transfers and is not
    built here (to decide: it is the permissions app's to offer). Not added to the
    client plugin or the terminal view. Reverse: easy.

94. **The Transact change (40, 42: the block's merkle root saved as a budgeted system
    write) adds nothing to a transaction that emits no merkle event: compared.** One
    plain transfer with no merkle event, on this branch at 2fc4697dd and on the base
    (`bytemaster/head` as fetched): the same 49 trace entries, the same 119 store
    operations, and the payer's fuel identical to the unit. Measured by the node-side
    run of 6 December (instrumented node, not committed). So the system write happens
    only where a merkle event was emitted.
95. (Superseded by entries 118 and 122: there is no stored event and no `trustee_tag`
    index.) **`eventsOf` for one ticket is read from an index** (asked by the escrow app,
    #2410): a group index `trustee_tag` on the stored `transferred` event, declared at
    install: (trustee, kind, tag) of the from-side or of the to-side, with the token.
    With a token, a kind and a tag `eventsOf` reads it and costs the rows it returns;
    with fewer it filters the trustee's transfers as before. **Cost:** two more keys
    for each stored transfer, in the events service's query-side storage; nothing in
    objective state or in the action service. Alternative: an index without the token
    (the events service's group index needs one more column asked with `=`; the token
    is the one an escrow always knows). Reverse: easy before a chain exists.
96. **The plugin's `transfer.take-back`** (for #2410): the user takes funds back out
    of an escrow it is the trustee of, `{user, beneficiary, kind, tag}`, into its
    balance; `authorized(High)` like the other transfers. Before, only `cancel` (a
    waiting transfer) and `withdraw` (what somebody else holds for the user) existed.

## The names, the icon, the holder verbs, the named bytes (17 December)

What this step built where the owner's rule left room. His rules themselves (a token is
`issuer.name`, one 64-bit name, no symbol service, `psi` issues the network's token, the
icon as a content reference) are his and are not repeated.

97. (Superseded by entry 127.) **The service checks a name only for 0** ("not a token name"), not that the number
    is a text's code. Why: the coder's tables are about 3 KB of data and the action
    service's data is limited by a test (`footprint::DATA`, 23,000 bytes), a limit that
    is the owner's and is not raised. Whoever sends a name makes it from text
    (`TokenName::from_exact`). Consequence: a number that is no name's code can be
    stored; such a token is shown as an unnamed one (`issuer.#number`), and since a
    name is given once it cannot be named again. Alternative: validate on chain.
    Reverse: small (one check), at the cost of the memory.
98. **A name's code is not an account's number** (another coder), so "the name is the
    issuer's account name" compares TEXTS (`label`). Why: an account's name has at most
    10 characters; a token's 18. Reverse: none wanted.
99. **The icon is a row holding a content id; the service does not ask the store.**
    `setIcon(token, handle)` checks only that the 36 bytes are a content id's ("not a
    content id"). The wallet stores the image in the user's own files in the Files app
    (`apps/tokens/icons/<token>`) and nothing keeps it stored: if the user deletes the
    file, the token shows no icon. The size and type rules are the wallet's, not the
    chain's. Alternative: the token service pins the file (a call to the store on the
    issuer's action). Replaces: a file in `sites` linked as `/icon/<token>` on the
    tokens site, at most 32 KiB, with an icon type. Reverse: medium.
    CHANGED SINCE: the service does ask the store, for the file's size (`ipfs+1`:
    `fileSize`): a file the store does not have, or one over 32 KiB, is refused. It still
    pins nothing.
100. **Three verbs for the issuer's record of a holder:** `allowHolder`, `denyHolder`,
    `forgetHolder`, in place of `setHolder(token, account, n)`. Why: an action whose
    argument is a bare number says nothing in a schema. The stored row, the event
    `HolderSet` and the query `holder` still carry 0, 1 or 2. Reverse: small.
101. **`setTokenConf(token, setting)` takes bit values** (any of 1, 2, 4, several at
    once), the values `createWith` takes, and has no `enabled`: a setting is never
    turned off. 16 is refused ("this setting is fixed when the token is created"); 0 or
    an unknown bit is "no such setting". Replaces an index (0, 1, 2) and a flag.
    Reverse: small.
102. **The interface's bytes are named types** (`Kind`, `TransferFlags`, `Terms`,
    `Orders`, `TokenSettings`, `Proxies`): one byte each on the chain, a number in JSON.
    `Kind` stays an open byte (16 to 255 are each trustee's own), with `KindName` for the
    four the service owns; the kind of a transfer that waits is `WAITING` (it was
    `PENDING`). The client API crate keeps plain `u8` for these (it depends on psio
    only). Reverse: small.
103. **A volume is one 128-bit member** of the token's record (`volume`, `moved`), in
    place of two 64-bit halves each. Reverse: small (layout).
104. **`Form.confirm` is removed** from the client API.

## The final address, the tag, the query's types (17 December)

105. **An address is 25 fixed bytes, declared final:** `{trustee, beneficiary, kind:
    Kind, tag: Tag}`, two accounts, one byte and one 64-bit number, nothing before or
    between them (`definition_will_not_change`; a test holds the bytes). It replaced a
    tag of 16 bytes carried as 32 hex digits of text. An address row is a stored key
    of 40 bytes and a value of 40, billed 117 (`the_disk_a_transfer_uses_is_what_it_was`);
    it was 48 + 48, billed 144. Reverse: hard once other services store addresses.
106. **A tag is never text.** `Tag(u64)`, 0 for none and no other "none"; 8 bytes
    little-endian in PSSZ, big-endian in a key; as text its decimal digits (bare up to
    2^53 - 1, in quotes above), in JSON, in a query sent as text and in a cursor
    (`7/alice/16/0`). Never hex and never a name on the chain's side. Reverse: medium.
107. **The tag of a transfer that waits is the first 8 bytes of the hash** of the
    transaction's id and the transfer's particulars, 0 made 1 (it was the first 16).
    Temporary: the transfer's sequence number (gofractally/psibase#2580) replaces it.
    Cost meanwhile: odds of 1 in 2^64 that two waiting transfers of one sender to one
    receiver in one token share a row. Reverse: easy.
108. **A sub-account's name is a name's 64-bit code.** The wallet's rule, no change on
    the chain: 1 to 18 of `a`-`z`, `0`-`9`, `-`, a letter first, no two hyphens
    together, lower-cased as typed; the tag is `name_to_number(name)`, the coder of a
    token's name. A tag is shown as nothing (0), as a name only at the user's own
    sub-account (types 16 and 17, the tag a name's code), and everywhere else as its
    decimal number (`tag_name`, `tag_text`): an app's tag is that app's number, whatever
    word it happens to be the code of. It replaced the name's bytes as the tag (up to 16
    bytes of any text). Reverse: small (the wallet's).
109. **The stored `accepted` history event is removed**, with its two indexes and the
    query `accepted`. Why: who accepted is state (the balance row; the display index
    behind `holders` for an issuer that sees all), and nothing read the event. The UI
    event `Accepted` (11) stays. `HISTORY` is 0, 1, 2, 12, 13, 17. Reverse: small.
110. (Superseded by entry 118: there is no stored `transferred` event.) **The stored `transferred` event's tag columns are signed** (`from_tag`, `to_tag`:
    `i64` with the tag's bits). Why: the stored history is read through SQLite, which
    has no unsigned 64-bit number; an unsigned column from 2^63 up reads back as a
    rounded floating-point number and cannot be sought by its value, and half of all
    tags are that large. The query service answers `Tag` unsigned; `eventsOf` gives the
    stored rows as they are. Alternative: text columns. Goes with the stored history's
    move to tables of the service's own. Reverse: small.
111. **The query schema's values have named scalars:** `TokenId`, `Amount`, `Volume`,
    `Day`, `Tag`, `Kind`, `Terms`, `Orders`, `TransferFlags`, `TokenSettings`, `Proxies`,
    `HolderState`, `TransferData`, `TokenName`, `ContentId`; a token's `cancelled` is a
    nullable time (null: live). Why: a bare number or text says nothing in a schema.
    Reverse: small.
112. **By-key query fields have list forms:** `addresses(tokenId, keys)`,
    `tokensStats(ids)`, `tokensByName(names)`, `holderStates(tokenId, accounts)`: at
    most 100 keys, answered in the order asked, each entry by the single form's own
    permission rule
    (`the_list_forms_answer_in_the_order_asked_and_refuse_what_the_single_form_refuses`).
    Reverse: small.
113. **The client API's `Address` stays a view's record**, not the 25-byte twin: account
    names as text, `kind: u8`, `tag: u64`, and `name` (the tag as the name it is, written
    by the plugin). `accept`, `decline`, `cancel`, `withdraw` and `set_up_escrow` take
    `tag: u64`; `Draft.tag` stays typed text, read by `typed_tag`, which takes a number
    anywhere and a word only at the user's own sub-account (a word typed anywhere else is
    refused, not turned into its number). Reverse: small.

## After the review of step 2 (17 December)

114. **A name, once given, is never given again** (the owner: "name is set and never
    changed"). `sweep` with `record` leaves the name's row, so the issuer's later
    `setName` and `createNamed` of that name are refused: "the issuer has used this
    name before" (one sentence for a name of a token it has and of one since swept; it
    replaced "the issuer has a token of this name"). The row is kept as it is, with its
    second-key entry: 68 stored bytes (15 + 21, 27 + 5), paid for when the name was
    given; a sweep frees none of it. No reader finds a token by a swept token's name:
    `getName` reads the token's record, `getNamed` checks it, and the query
    `tokenByName` reads the token. Alternative: a table of used names alone (about 44
    bytes, one more table in the action service). Replaces: "swept, the name is the issuer's
    to give again" (decision 7 of the names). Reverse: small in code; a name given
    again cannot be taken back.
115. **`issuer.#number` names the token of that number only where that account is its
    issuer.** `tokens_core::name::typed` gives the issuer with the number, and every
    reader checks it against the token's record (`logic::number_is_of`); another
    account's is refused: "bob.#7 is not a token: token 7 is alice.gold." The number
    alone (`7`, `#7`) names the token whoever issued it. Reverse: small.

116. **The events are numbered 0 to 16 with none left out.** Number 8 was left unused
    when the symbol's event went; with no chains to keep, the events after it each moved
    down by one: `HolderSet` 9 to 8, `OrdersSet` 10 to 9, `Accepted` 11 to 10,
    `ProxiesSet` 12 to 11, `Cancelled` 13 to 12, `Swept` 14 to 13, `TokenRemoved` 15 to
    14, `NameSet` 16 to 15, `DayClosed` 17 to 16. `EVENT_COUNT` is 17 and `HISTORY` is
    0, 1, 2, 11, 12, 16; a stored `tokenLog` row's `kind` is its event's number, so
    proxies are kind 11 and a cancellation kind 12. (Earlier entries of this record
    name the numbers of their day: 61 and 109.) Reverse: none wanted. (Since entry 118
    there is no `HISTORY` list and no `tokenLog`: every event is a UI event.)

## Numbered transfers and the history log (step 3, 18 December, gofractally/psibase#2582)

117. **Every transfer takes one number of the chain's sequence** (`Seq`,
    `psibase::get_sequence`, #2580), once the built-in rule is known to run and before any
    row is read, and the action answers it (`transfer`, `baseTransfer`, `mint`, `burn`,
    `issuerEvent`; `Seq::NONE` where the issuer's service did a proxied transfer itself).
    A waiting transfer's tag is that number, so two transfers alike in everything wait as
    two rows. The block's time is the number's high half: the service reads no status row
    and calls `transact` no more. Reverse: none wanted.
118. **History is a log in the service's own tables; the stored history events are gone**
    (`transferred`, `tokenLog`, `dayclosed`, their indexes with the `events` service, and
    the packages `Events` and `EventsService` as dependencies). An entry is a transfer (with
    its memo and data), a change to a token, or a swept row that held funds, under its
    number. Indexes: `(account, seq)` and `(account, token, seq)` for every party of the
    entry; `(token, seq)` only for a token whose issuer sees all and keeps a history. The
    rule is `core/src/log.rs`, over a store; the rows are written raw by
    `service/src/history.rs` (a value does not repeat its key). Reverse: large.
119. **Phase 1: the rows are in the main state and are billed to the transfer's payer**: 211
    bytes in 5 rows, billed 316, for a transfer between two own balances with no memo and
    no data. Whoever's transaction removes an expired entry is credited its bytes. The
    place is one constant (`INDEX_DB`). Alternative: the key-only indexes in the write-only
    database, unbilled. Reverse: one constant.
120. **An entry is kept 18 months** (548 days, counted from the entry's own number to the
    number of the entry being written). Each new entry removes up to two expired ones,
    oldest first; `cleanLog(n)`, which anyone may call, up to 64 more, and answers how many.
    A waiting transfer older than that keeps its row and its funds and loses its memo.
    Reverse: constants.
121. **The issuer's list of every transfer of its token is a setting that goes on and off**
    (`KEEPS_HISTORY`, 8; `setHistory`), only on a token whose issuer sees all;
    `setTokenConf(8)` is refused. Entries are listed from the moment it is on. The query
    `tokenHistory` answers only while it is on. Alternative: see `DECISIONS-FOR-REVIEW.md`.
    Reverse: small.
122. **The query service reads the log**: `transfer(user, seq)` and `transfers(user, seqs)`
    (a non-party is refused, not answered null), `history` and `tokenHistory` with typed
    cursors (`Seq`; `ActivityConnectionBySeq`), `AddressRow.transfer` (a waiting row's
    sender's memo, by the row's tag; null for a row of any other kind), `Transfer.waited`;
    and for a party's own services `transfersOf(party, seqs)` and `transfersIn(party,
    token_id, counterparty, kind, tag_prefix, after, limit)` in place of `eventsOf`. The
    filters of `history` and of `transfersIn` have no index: at most 512 entries are read
    a request, and the answer says where it stopped. `headBlock` stays for now. Reverse:
    medium (the views read these).
123. **A token's day totals are rows of `DayTable`** (it was the stored event `dayclosed`),
    written by the first counted movement of a later day, kept 18 months, removed with the
    token's record. The UI event `DayClosed` stays. Reverse: small.
124. **The log's tables are numbered 100 to 103**, not 11 to 14: the tables declared with
    `#[table]` are numbered from 0 with no gap, and `DayTable` is 11. Reverse: none on a
    new chain.
125. **A trustee opens a row empty with no standing order**: `setOrder(.., false, terms)`
    on an address with no row, with terms that keep the row at zero (32; refused without:
    "an escrow opened empty needs the term that keeps it at zero (32)"). Why: `on = true`
    was the only way to open a row empty, and left the trustee's proof order on it.
    Reverse: small.
126. **The model makes the chain's numbers** (the block's seconds, then the count of numbers
    given in the block), gives a failed action's numbers back, and mirrors the log, its
    indexes and the day rows; `MemLedger::check` replays the log into balances while no
    entry has expired. Reverse: none wanted.
127. **A name is the exact code of its text, checked on chain** (`setName`, `createNamed`:
    "not a token name"), and the memory test no longer limits the action service's data
    bytes (the coder's tables are in the service). Replaces entry 97. Reverse: small.
128. **Not built in this step:** the UI events declared and bounded (a `tokens-events`
    crate; they are still packed by hand); phase 2 of the log (an index service); an index
    for the filters of `transfersIn`.

### Observed by an app built on tokens (gofractally/psibase#2410; recorded, not built)

- A payer that funded `{T, B}` and is neither its trustee nor its beneficiary reads
  neither the row nor its events afterwards.
- A transfer's live event reaches only the parties of its two addresses.
- The wallet cannot name a trustee's kinds from 16 up (it shows the number).
- An offer cannot restrict who deposits, or under which tag.
- A trustee service's own query service (`T+1`) is not answered as the trustee: the
  action reads check the sender exactly, and only tokens' own sub-accounts read its
  stored events. The smallest rule proposed (to confirm, not built): a sub-account asks
  as its parent in the one read rule, and two read-only actions on the query service
  (`heldBy`, `eventsOf`) answer a sender whose parent is the trustee.

### From the review, not fixed

- The page-to-press carrying of the terms a deposit states (46).
- Mint and burn's cost (41): addressed by the totals row (80); to be measured.
