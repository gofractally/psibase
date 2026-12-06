# tokens2: what needs your answer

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
3. **The billing service reads its fuel row in tokens2 by privilege** (one row read before
   each run). Alternative: ask tokens2 by an action: one more entry per transaction, no
   privilege. [35]

## Proxied tokens and cancelling (being built to these; say if any is wrong)

4. **A proxied token must be registered "issuer sees all" and must keep the right to
   cancel**, as well as full take and freeze (yours). Alternative: only take and freeze
   are required. [77]
5. **A base action (`baseTransfer` …) is callable only while that group's proxy bit is
   set**, not merely while it may still be set. [74]
6. **An issuer-override event is never a merkle event** (tokens2 cannot vouch for books the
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
12c. **tokens2 checks a transfer's shape before asking the issuer** (amount, memo, data,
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
