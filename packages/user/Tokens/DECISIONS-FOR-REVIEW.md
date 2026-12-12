# tokens: what needs your answer

Only the choices that are still yours to make. Each line: the question, what is built or
planned now, and the alternative. Numbers in brackets point to the full record,
`DECISIONS-RECORD.md` (every choice, with why and how hard it is to reverse). What you have
already decided is in gofractally/psibase#2404 and is not repeated here.

## Holding a landing (the reviewer waits on these)

1. **Must a transfer into ANOTHER trustee's escrow state the terms the sender expects?**
   Now: it may leave them unstated. `transfer` has the byte `terms` (your form: 0 =
   nothing stated; `deposit` is deleted); stated, the transfer is refused when the
   escrow's terms differ; unstated, it lands on whatever the row has. Alternative: 0 is
   refused for a transfer into somebody else's namespace. [46, 69]
2. **The transaction service now saves the merkle root as a system write** (billed to
   nobody, 4,096-byte budget), because any transaction that emitted a merkle event failed
   on a billing network. So a merkle event costs its sender no disk. Alternative: bill it
   before settlement (needs #2405). [40, 42]
3. **The billing service reads its fuel row in tokens by privilege** (one row read before
   each run). Alternative: ask tokens by an action: one more entry per transaction, no
   privilege. [35]

## Proxied tokens and cancelling (being built to these; say if any is wrong)

4. **A proxied token must be registered "issuer sees all" and must keep the right to
   cancel**, as well as full take and freeze (yours). Alternative: only take and freeze
   are required. [77]
5. **A base action (`baseTransfer` …) is callable only while that group's proxy bit is
   set**, not merely while it may still be set. [74]
6. **An issuer-override event is never a merkle event** (tokens cannot vouch for books the
   issuer keeps). So an own-books token cannot produce proofs for a bridge. [76]
7. **Four proxy bits: transfer, accept, set-up, read.** Alternative: a bit per action.
   [66, 71]
8. **Cancel binds the issuer too:** after cancelling nothing moves, the issuer can only
   sweep. Alternative: the issuer may still move funds until the deadline. [81]
9. **A stranger who sweeps a cancelled token gets half the storage refund** (billing's
   existing fee share on freed space). Alternative: the full refund for sweeping. [88]
10. **A cancelled token's record goes when no funds are left** (issued == retired). A
    number at or below `last_token` with no record is a finished cancelled token, and
    anything still stored under it (rows that hold nothing, offers, holder records) is
    swept by anyone at any time. No counter on the transfer path; no tombstone (ids come
    from a counter that only grows). Alternative: the record strictly last, which needs
    a count written on every transfer that opens or removes a row. [85, 87]
11. **A rejection recorded in advance stops binding once the issuer gives up approving
    holders.** Alternative: it binds for ever. [61, 78]
12a. **A token made by plain `create` is open to all for good:** no rejection in advance
    is possible for it. A say over holders is a proxy right (`ACCEPT`), with what item 4
    requires. Alternative: advance rejections as a setting of their own. [78]
12b. **A base transfer still follows the receiving account's accept / ask / reject** on
    its own balance (it lands, waits under the issuer, or is refused); the issuer's
    authority is over taking. Alternative: a base transfer lands anywhere. [75]
12c. **tokens checks a transfer's shape before asking the issuer** (amount, memo, data,
    flags, addresses), so even a transfer the issuer handles whole has passed them.
    Alternative: the issuer is asked about anything. [72]
12. **"Issuer sees all" can never be given up either** (I read "non-revocable" as fixed in
    both directions). [63]

## Rules you may not expect

13. **An issuer that gave up taking can still freeze**, and a freeze is per address: a
    frozen holder can still pass on payments waiting for it and keep funds in pockets it
    opens itself. Alternative: one setting gives up both; freezing an account covers all
    its addresses of the token. [9]
14. **Nothing lets an issuer prove it will mint no more** (`max_issued` is set at creation
    and cannot be lowered). Alternative: an irreversible "mints no more" setting. [56]
15. **An accepted token's balance row is never removed** (it is the record of acceptance):
    one row per account and token, kept at zero for good, paid by the account. [57]
16. **Fuel is not refundable to the account** (only the billing service withdraws). [34]
17. **DECIDED by the owner, 6 December 2026: sign-up accepts nothing for the new account.**
    Its welcome balance waits, held by `genesis`, until the account accepts PSI and
    claims it; its own balance is 0 until then ("how did I get any PSI *before* I agreed
    to its terms?"). [36] Still for review under this number: the network token's issuer
    is the `genesis` account, so its terms page and any sale live on that account's site
    (alternative: a dedicated issuer account); the boot still accepts PSI as the first
    producer to place the treasury (a network's own account, before anybody exists); and
    **whether genesis should take back welcome payments never claimed**: the rule lets
    it (a waiting transfer's sender may take it back whole until it is claimed), nothing
    does, and each unclaimed sign-up is a row genesis pays for and 100 PSI out of the
    funds for new accounts. [36]
18. **Anyone can queue waiting payments for you in a token you never accepted** (they sit
    in the sender's namespace at the sender's cost, and show in your wallet). There is no
    per-account "reject unknown tokens". [3]
19. **Totals per account are exact only up to 100 rows** ("and more" beyond) until the
    indexer of #2405. [28]
20. **A new escrow's default lets the beneficiary withdraw, in part**; an offer must allow
    at least one side to withdraw. [5, 6]
21. **To have the acceptance of a waiting transfer proven, the sender adds the set-up
    action for that escrow in the same transaction** (two actions, since transfers no
    longer set standing orders). [17, 18]

## Designed, not built

22. **The withdraw delay.** Open in its design: a delay only on your own addresses (not on
    an escrow someone else holds for you); no fee exemption (savings in a pocket, your
    balance for spending and fees); only the receiver claims after release. [38]

## A token's name (built 9 December; say if any is wrong)

The owner's rule: an issuer assigns a name to its token number; a token is shown as
Issuer.Name unless a symbol is registered for it on this chain, and even then an (i)
beside the symbol shows Issuer.Name; names are at most 6 characters and unique per issuer.
What was chosen where the rule left room, one line each, with what was not chosen:

1. **The name's letters:** 1 to 6 of `A-Z` and `0-9`, a letter first ("PSI", "A1").
   Not chosen: lower case or mixed case (two names that differ only in case would look
   alike), a dot or a hyphen (the dot is what separates the parts of what is shown).
2. **A name is given once and never changed or removed.** Not chosen: the issuer may
   rename (a name people have learned would come to mean another token).
3. **A group, of the issuer's own choosing, stands between issuer and name**
   (`bridge.open.PSI`): empty, or 1 to 12 of `a-z` and `0-9`, a letter first; the pair
   (group, name) is unique for the issuer. This is how ONE issuer account holds PSI of
   two networks. Not chosen: an issuer account per network (`bridge.open` as an
   account); a longer name ("OPNPSI" within 6 letters).
4. **The service does not require a name when a token is created;** `createNamed` gives
   one at creation and `setName` later. A token with neither name nor symbol is shown as
   `issuer.#number`. Not chosen: `create` refuses without a name (the bridge creates a
   wrapped token before it knows the other network's proven name; and `create` is called
   by other packages).
5. **The wallet's own create form and terminal form REQUIRE a name** (`create_named`); a
   name typed in lower case is put in capitals. The wallet gives no group: a group is for
   issuers that are services. Not chosen: an optional name in the form.
6. **The network's own token is `genesis.PSI`** (the boot's `create_token` names it
   "PSI"), shown as PSI with `genesis.PSI` behind the (i).
7. **The name is a row of its own** (`NameTable`: token, issuer, group, name; second key
   issuer+group+name), not members of the token's record, so the record every transfer
   reads is no larger. The name of a cancelled token goes when its record is swept, and
   is then the issuer's to give again.
8. **A token is typed as it is shown:** `alice.GOLD`, `bridge.open.PSI`, `alice.#7`
   (also in lower case), beside its symbol and its number. `a.b.NAME` is read first as
   a's token NAME of group b, then as the token NAME of the account `a.b`.
9. **On a token's own screen the issuer's name is written out beside the symbol**
   ("PSI · genesis.PSI"); in lists it is behind the (i). The terminal, which has no (i),
   writes it out on the token's screen and in its facts.
10. **A token's number** is no longer in sentences or headings: it is one of the token's
    facts ("Number #3"), and stays what a person may type.
11. **The three groups of a token's screen in plain words:** "HELD FOR YOU (yours, kept
    by someone else)", column "Kept by"; "HELD BY YOU FOR OTHERS (theirs, kept by you)",
    column "Belongs to". The words trustee and beneficiary are behind the (i) beside each
    heading, on the page only. This changes the layout approved on 5 December, which said
    "(you are the beneficiary)" / "(you are the trustee)" and "Trustee" / "Beneficiary".
12. **A receiver written `name@network`:** `name@<this network>` is just `name`. For
    another network the wallet's send page does not refuse: it shows who and where, and
    its button is a plain link to the bridge's form with who, which token and how much
    (`bridge.<network>/?to=&token=&amount=`); the memo and "wait for them to accept" are
    not offered there (the bridge's form has its own). The terminal form says "<name> is
    on another network, <network>. Send it with the Bridge app." Not chosen: the wallet's
    plugin calling the bridge's (the wallet must not depend on the bridge).
13. **`wallet_test.py`, the issuer's say over its holders** (gofractally/psibase#2464):
    the checks stay, and the token they use is now created with that right
    (`create_named` with `may_proxy` 2), since the right is given at creation or never.
    Not chosen: removing the checks.
14. **Fuel on the page:** the page no longer asks the billing service's plugin what the
    account's credit is; the fuel row shows what the token service holds (the escrow) and
    says the credit is not in it. Not chosen: keeping that call, which gave the page a
    supervisor of its own and stopped it working under the dock.
15. **Symbols** are bought, put on a token and taken off in the Symbol app; the wallet's
    Issue page shows a token's symbol and links there with the token. Not chosen: the
    wallet's own two-step components.
16. **The wallet's pages use only the host** (`index.html` says host-only): every read and
    command goes through the wallet's client plugin, which gained `token_history`,
    `address_history`, `address_at`, `holders` and `holder` for its own pages.
17. **What an asking app's page shows when the wallet must ask:** "Wallet needs your OK:
    @symbol wants to move 5.0000 PSI." The app is named as its account (`@symbol`): the
    plugin knows no display name.
18. **A sender's memo is shown as written.** "from <network>" on an arrival is the
    bridge's memo to write; the wallet does not rewrite it.
19. **`issued_by_user`** (the tokens a person created, for another app's picker) is told
    under the existing read grant, whose sentence is unchanged. Not chosen: a grant of its
    own.
20. **After a decision on the approval page** the plugin tells the host where the person
    goes back to (`dismiss_to`) and the page does nothing. Where a host does not take
    that call the page still goes back by itself, as before.
21. **In a frame, focus does not start Approve's wait again** (the press that gives a
    frame focus was being dropped); the wait after the request comes on screen and after
    the document becomes visible still holds.
22. **The two calls that added a deposit or a withdrawal to an app's transaction with
    nobody asked are removed** (9 December): no plugin called them any more.
23. **The browser test** no longer checks what goes over the events socket (the host's
    frame holds it now; the plugin's own tests hold its subscription), and it SKIPS, and
    says so, the five steps that act as the symbol service from the command line on a
    chain that refuses that.

## A token's public totals (built 10 December, gofractally/psibase#2470; say if any is wrong)

Decided by the owner: the totals are in the token's own record; a transfer is a movement
after which the tokens are ANOTHER ACCOUNT'S (the beneficiary changed), whoever keeps them;
the same account's tokens going into another's keeping or out of it (the trustee changed)
are a custody move, counted apart; one sub-address to another of the same two accounts is
counted nowhere; issuing and retiring are movements like any other, with no rule of their
own; the day's event also carries what had been issued and retired. The one place all of it
is decided is `core/src/stats.rs` (`counted`). What was chosen where that left room:

1. **A transfer that waits is counted once, when it is sent** (`A_CLAIM_IS_CUSTODY` =
   false): the receiver taking it into their balance is by the letter a custody move (the
   same account's, out of the sender's keeping) and is not counted as one. Sent back or
   taken back it is the sender's again: a second transfer. Not chosen: counting the claim
   as a custody move; not counting what comes back.
2. **Holders are the accounts whose OWN BALANCE of the token is not zero.** What an app
   keeps for an account does not make it a holder; an account that only accepted the token
   is not one. Kept exact with each movement, at no read or write more. Not chosen: every
   account something is held for (a counter per account and token to know when the last
   of it leaves); the accounts that accepted the token (never goes down).
3. **Issue and retire in practice**, by the common rule: the unissued and the retired
   address are the issuer's own (`{issuer, issuer, kind}`). A mint into the issuer's own
   balance is the issuer's tokens staying the issuer's: in no total. An issue straight to
   another account is a transfer. A holder retiring tokens is a transfer (to the issuer's
   retired address). The issuer retiring its own is in no total.
4. **The day's event carries the totals AT THE CLOSE of the last day on which the token
   moved**, and is emitted by the first movement of a later day (`dayclosed`: token, day,
   transfers, volume, moves, moved, holders, issued, retired; cumulative). The day that
   is not over has no event: its totals are the record's (`tokenStats`). Not chosen: an
   event at the first movement of a day carrying totals that already include it.
5. **A movement that only issues or retires is of its day too**: it closes the day
   before, though it may be in no other total, so that what was issued on a day is not
   put on an earlier one.
6. **The day is read from the chain's status row** (one read, nothing unpacked), by each
   movement that counts or changes the supply. Not chosen: asking `transact` for the
   block's header, a call to another service on every transfer.
7. **Movements a token's issuer's contract keeps in its own books** (`issuerEvent`, and a
   transfer the issuer's contract handled itself) are not in the totals: this service
   moved nothing. Not chosen: counting what an issuer says moved.
8. **A cancelled token's holders are not counted down as it is swept.**
9. **A volume is a 128-bit number**, kept as two 64-bit halves in the record (as an
   address's tag is), and written as digits in the stored event and by the query. The
   service has NO action that answers the totals (another service reads the record's
   table); one was written and taken out to keep the service's data within its limit.
   What was issued and retired is where it was (the totals row); the token's page already
   shows both ("Ever minted", "Destroyed").
10. **The totals are not part of a page's live wallet**: they change with every transfer
    and no event says each change. A page reads them when it shows them
    (`token_stats`), and again when the window is looked at.
11. **History is the least there is**: `tokenDays` gives the last days' events (at most
    100). A series by week or month, kept for good, is the later step with its own
    indexer.
