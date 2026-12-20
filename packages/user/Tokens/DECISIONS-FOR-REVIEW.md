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
9. **A stranger who sweeps a cancelled token is credited nothing for the rows it frees**
   (billing's rule as it is now: the freed bytes go to the pool of the accounts that paid
   for disk; the sweeper pays its transaction). It replaced "half the storage refund".
   Alternative: a reward for sweeping. [88]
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
    Its welcome balance waits, held by `genesis`, until the account accepts the network's token and
    claims it; its own balance is 0 until then ("how did I get any PSI *before* I agreed
    to its terms?"). [36] ANSWERED under this number (17 December): the network token's issuer
    is a dedicated plain account, `psi`, whose host serves its terms page through the
    `terms` service (it was the `genesis` service). Still for review: the boot still accepts the token as the first
    producer to place the treasury (a network's own account, before anybody exists); and
    **whether genesis should take back welcome payments never claimed**: the rule lets
    it (a waiting transfer's sender may take it back whole until it is claimed), nothing
    does, and each unclaimed sign-up is a row genesis pays for and 100 of the token out of the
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

## A token's name (built 9 December, rebuilt 17 December; say if any is wrong)

The owner's rule as it stands now: a token is `issuer.name`; the name is one 64-bit
number in the identifier-name coding, at most 18 characters, with a hyphen for grouping;
a token named as its issuer's account is called by the name alone; there is no symbol
service. (The first build, of 9 December, had names of 1 to 6 capital letters, a separate
`group`, and a symbol shown in place of the name; each point below says what it replaced.)
What was chosen where the rule left room, one line each:

1. **The name's letters:** at most 18 of `a`-`z`, `0`-`9` and `-`, a letter first, no two
   hyphens together (`mybank.usd-savings`, `bridge-a.btc-main`); stored as one 64-bit
   number, the text's code (`psio::compress_name`). Nothing is put in capitals anywhere.
   (It replaced 1 to 6 of `A-Z` and `0-9` kept as text.) A text of 12 to 18 characters
   whose code does not fit 64 bits is no name; the plugin says so in words.
2. **A name is given once and never changed or removed.** Not chosen: the issuer may
   rename (a name people have learned would come to mean another token).
3. **Grouping is a hyphen inside the name, of the issuer's own choosing**
   (`bridge-a.btc-main`); the name is unique for the issuer. This is how ONE issuer
   account holds the tokens of two networks. (It replaced a separate `group` between
   issuer and name, `bridge.open.PSI`; there is no `group` argument, field or column any
   more.)
4. **The service does not require a name when a token is created;** `createNamed` gives
   one at creation and `setName` later. A token without a name is shown as
   `issuer.#number`. Not chosen: `create` refuses without a name (the bridge creates a
   wrapped token before it knows the other network's proven name; and `create` is called
   by other packages).
5. **The wallet's own create form and terminal form REQUIRE a name** (`create_named`); a
   name typed with capitals is read as small letters. Not chosen: an optional name in the
   form.
6. **The network's own token is `psi`**: issued by the plain account `psi` (the Genesis
   package makes it; `genesis.create_token` creates the token as `psi` and names it
   `psi`), so its label is the one word. (It replaced `genesis.PSI`, issued by the
   `genesis` service.)
7. **The name is a row of its own** (`NameTable`: token, issuer, name; second key
   issuer+name; every member of fixed size), not a member of the token's record, so the
   record every transfer reads is no larger. The name's row is never removed: when a
   cancelled token's record is swept the name stays used, and the issuer can give it to
   no other token ("the issuer has used this name before"). Decided by the owner ("name
   is set and never changed"); it replaced "swept, the name is the issuer's to give
   again", under which `issuer.name` could come to mean another token. What stays is 68
   stored bytes (the row, 15 + 21; its second-key entry, 27 + 5), paid for when the
   name was given.
8. **A token is typed as it is shown:** `psi`, `mybank.usd-savings`, `alice.#7`, beside
   its number (`7`, `#7`). One word is the token of that name issued by the account of
   that name. Capitals typed are read as small letters. (It replaced `alice.GOLD`,
   `bridge.open.PSI` and the two readings of `a.b.NAME`.)
9. **A token is called one way everywhere** (`label`): the name alone where it is the
   issuer's account name, else `issuer.name`, else `issuer.#number`. Nothing else stands
   beside it. (It replaced the symbol with the issuer's name behind an (i).)
9a. **The service checks only that a name's number is not 0.** It does not check that
   the number is a text's code: the coder's tables do not fit the action service's data
   limit. A token named with a number that is no name's code is shown as an unnamed one.
   Not chosen: validating on chain (raises the memory limit, which is the owner's).
   Open: nothing lets such a token be named properly afterwards (a name is given once).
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
15. **There are no symbols** (17 December): the Symbol package is removed, and the
    wallet's symbol methods and forms with it. (This point said that symbols were
    bought, put on a token and taken off in the Symbol app.)
16. **The wallet's pages use only the host** (`index.html` says host-only): every read and
    command goes through the wallet's client plugin, which gained `token_history`,
    `address_history`, `address_at`, `holders` and `holder` for its own pages.
17. **What an asking app's page shows when the wallet must ask:** "Wallet needs your OK:
    @bridge wants to move 5.0000 psi." The app is named as its account (`@bridge`): the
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
    frame holds it now; the plugin's own tests hold its subscription), and the steps
    that acted as the symbol service went with that service.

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
   moved**, and is emitted by the first movement of a later day (`DayClosed`: token, day,
   transfers, volume, moves, moved, holders, issued, retired; cumulative). The same
   figures are one row of the service's `DayTable` (it was the stored event `dayclosed`),
   kept 18 months and paid by the transaction that closes the day. The day that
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
9. **A volume is a 128-bit number**, one member of the record (it was two 64-bit
   halves), written as digits in the stored event, and answered by the query as the
   scalar `Volume` (digits as text, 16 bytes in pql). The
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

## The address, the tag and the query's types (built 17 December; say if any is wrong)

An address is `{trustee, beneficiary, kind, tag}` in 25 fixed bytes, declared final
(`definition_will_not_change`): two accounts, the `Kind` byte and the `Tag`, one 64-bit
number. It replaced a tag of 16 bytes written as 32 hex digits.

1. **A tag is a number and never text.** 0 is "no tag" and the only "none". As text (a
   query sent as text, a cursor such as `7/alice/16/0`) it is its decimal digits; never
   hex, never a name. Not chosen: a text form of its own.
2. **What a person sees for a tag is the wallet's rule, not the chain's**
   (`tag_name`, `tag_text`, `tag_of_text` in the client API): nothing for 0; a name only
   at the user's own sub-account (trustee and beneficiary the user, type 16 or 17, the tag
   a name's code); everywhere else the decimal number. So an app's tag (a market, a ticket,
   a waiting transfer) is never shown as a word, though many small numbers are some word's
   code. Not chosen: showing every tag that is a name's code as that name.
3. **A sub-account's name is a name as a token's is** (1 to 18 of `a`-`z`, `0`-`9`, `-`, a
   letter first, no two hyphens together; capitals typed are lower-cased), and its tag is
   the name's 64-bit code. It replaced a name of up to 16 bytes of any text kept as the
   tag's bytes. A name whose code needs more than 64 bits is refused in words.
4. **The tag of a transfer that waits is the transfer's own number** (`Seq`, one value of
   the chain's sequence, gofractally/psibase#2580). It was the first 8 bytes of a hash of
   the transaction's id and the transfer's particulars. Two transfers alike in everything
   within one transaction now wait as two rows.
5. (Closed: the stored `transferred` event and its signed tag columns are gone. History is
   the service's own log, whose keys and values hold a tag as 8 unsigned bytes.)
6. **The client API's `Address` is not the 25-byte address.** In `tokens-client-api` it is
   `{trustee: text, beneficiary: text, kind: u8, tag: u64, name: text}`: account names as
   text, and the tag's name beside the tag, for views. The plugin converts. An app that
   wants the chain's bytes uses the SDK's type.
7. **`Quantity` is not declared final.** `Address`, `IssuerName`, `OfferKey`, `TokenName`
   and `ContentId` carry `definition_will_not_change`; `Quantity` (one 64-bit member)
   does not. Whether it should is not decided.
8. **The query's values have named scalars**, and each has a text form and a binary
   form. Through the node's text door (`/graphql`) the text forms of `Amount`, `Volume`
   and `Tag` are right only where the converters between text and pql know those scalars;
   the chain test reads them through psio's own client.
9. **By-key fields have list forms** (`addresses`, `tokensStats`, `tokensByName`,
   `holderStates`): at most 100 keys, answered in the order asked, each entry answered or
   refused by the single form's rule.
10. **Who accepted a token is state, not history.** The stored `accepted` event, its
    indexes and the query `accepted` are removed; the UI event `Accepted` stays.
11. **Other services' tags are their own numbers, and one of them is temporary too.** The
    escrow app's tag for a deal is its own count, one more at each opening, from 1, never
    given twice (`packages/user/Escrow/core/src/lib.rs`, `take_number`). Step 3 did not
    change that: the escrow app keeps its own count, and only follows the token service's
    new interface.

## Numbered transfers and the history log (step 3, built 18 December, gofractally/psibase#2582; say if any is wrong)

Every transfer takes one number of the chain's sequence and returns it; the stored history
events are gone; history is a log in the service's own tables, read by the query service.
What is built, and what was chosen where the issue left room:

1. **Phase 1: the log is in the main state and the transfer's payer is billed for it.** A
   transfer between two own balances with no memo and no data writes 5 rows of 211 bytes,
   billed as 316 (it was 0: the history store is not charged). Alternative, one constant
   (`INDEX_DB` in `service/src/history.rs`): the three key-only indexes in the write-only
   database, unbilled, leaving 142 billed. Phase 2 (an index service) is not built.
2. **Whoever removes an expired entry is credited its bytes**, not whoever paid for it: the
   next transfer's payer (each new entry removes up to two), or `cleanLog`'s caller.
   Alternative: none without storing the payer in each entry.
3. **The issuer's list of its token's transfers (`setHistory`) is read only while it is
   on.** Entries listed earlier stay until they expire and are read again when it is
   turned back on. It may be turned on and off at any time, also given at creation, only
   on a token whose issuer sees all. Alternative: turning it off ends the right to read
   what was listed for good (needs a stored "on since").
4. **A non-party asking for a transfer by its number is refused, not answered null**, and
   one such number refuses the whole list form (`transfers`). Why: a number is guessable.
   The action for a party's own services (`transfersOf`) answers `None` for it instead.
5. **The filters of `history` (`address`; `withoutTrustee` with `withoutKind`) have a
   budget and no index**: one request reads at most 512 of the account's entries, so a
   page may be short or empty with more to follow. Alternative: drop the filters and let
   the views filter the pages they have.
6. **The range read for a party's own services is `transfersIn(party, token_id,
   counterparty, kind, tag_prefix, after, limit)`**, ascending by number. `token_id` reads
   an index; `counterparty`, `kind` and `tag_prefix` are applied to the entries read, 512 a
   call. An index for either would add billed bytes to every transfer (by counterparty: 2
   rows of 35 bytes for a transfer between two accounts, 316 billed becoming 418; by the
   party's own kind and tag: one row of 36 bytes for each address that has a kind) and is
   not built.
7. **A change to a token is logged under its issuer's account** (and in the token's list
   while its history is on). No public query lists a token's changes.
8. **A token's day totals are a table in the main state** (92 bytes a token-day, paid by
   the transaction that closes the day), kept 18 months like the log.
9. **A trustee opens a row empty with no proof order to clear**: `setOrder(.., false,
   terms)`, with terms that keep the row at zero (32); refused without that bit.
10. **The log's four tables are numbered 100 to 103** and are written raw, not through
    `#[table]`: the declared tables must be numbered from 0 with no gap, so the numbers 11
    to 14 of the design could not be left to them (`DayTable` is 11).
11. **`headBlock` stays in the query schema for now**: the wallet's snapshot queries ask
    for it. History no longer needs it.
12. **The UI events are still packed by hand.** The declared, bounded form (a
    `tokens-events` crate) is designed and not built in this step.
13. **The memory test no longer limits the action service's data bytes**, and a name is
    checked on chain to be a text's exact code (the coder's tables are in the service).
