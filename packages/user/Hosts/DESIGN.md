# Hosts: design notes

What is built is described where it is built: the service (`service/src/lib.rs`),
the node's endpoint (`packages/local/XFiles/XFILES.md`). This note holds the two
designs that are **not** built (A: receipts and settlement; B: a host becomes a
producer), the proposals for packages that are other people's, and the decisions
that are the owner's to make. Names: package `Hosts`, service `hosts`, queries
`hosts+1` (crate `r-hosts`). #2331 calls the service `provider`; it is this one.

---

## A. Receipts and settlement (design only)

### Where it starts: #2331's prepaid one-way account

#2331 has: an account **deposits** on chain into a balance held between it and
one host; the host **records use on its own node** and prices it at its posted
prices; when what is owed reaches the deposit the host **claims** it; the account
cannot take a deposit back at will, it **closes** with a notice period; credit up
to the host's stated limit before any deposit. A claim there is the host's own
word (#2331 §7.1 leaves "how far a claim is trusted" open).

The owner's words now: *"OpenTransactions style triple signed receipts over the
root update. When the provider bills you they provide the latest receipt to the
network. The network becomes the settlement layer, the … receipts become the
lightning updates."*

**What this changes and what it keeps.** The deposit, the one-way rule, closing
with notice, the credit limit and the posted prices of #2331 stay as they are.
What is **replaced** is the claim: a host no longer claims on its own word. It
presents the latest receipt, which the account signed, and the chain computes
what may be taken. That answers §7.1: a claim is trusted exactly as far as the
account's own signature goes, plus storage time the chain computes itself.

### My reading of "triple signed" — TO CONFIRM

In OpenTransactions a receipt is the server's signature over the client's signed
request, and each new one carries the agreed balance, so the last receipt alone
proves the state and no history is needed. Three signatures:

1. **The account signs the request**: the root update (the new root, the next
   sequence number, the bytes it says it keeps, the time, the digest of the
   update before). *Built in v1* (`x-files.Root.v1`, the account's key in the app).
2. **The host signs the receipt** over (1) plus the terms it applies: its own
   measure of the bytes stored, its time, the price in force, and the
   **cumulative charge** up to that moment. *The counter-signature is built in v1
   (`RootAck`), without the price and the charge.*
3. **The account signs its acceptance of (2)**: "I agree that as of sequence N
   the cumulative charge is C and the price is P." This is what makes the
   receipt usable against the account on chain.

So: account → host → account, over one growing record. The order matters: the
host never holds a signature of the account over a charge the account has not
seen, and the account never holds a host receipt it has not accepted without
that being visible (the host refuses the next update until (3) for the last one
arrives: one update may be outstanding, never two).

The other reading, which I did **not** take: the three signers are the account,
the host and the **network** (a producer or the chain notarising each update).
That would put every update on chain, which is what receipts exist to avoid.
**Owner: which is meant?**

### The receipt

```
Receipt {
  chain_id, account, app, host, domain,
  sequence,            // of the root update it closes
  root,                // content id of the tree
  bytes,               // stored, as the host measures (the account sees its own figure in the update)
  time_ms,             // the host's time of this receipt
  price,               // per GB for thirty days, in the token's smallest unit, in force from time_ms
  charged,             // CUMULATIVE, from the opening of the channel to time_ms
  previous,            // digest of the receipt before
  account_request_sig, host_sig, account_accept_sig
}
```

`charged(N) = charged(N−1) + bytes(N−1) × price(N−1) × (time(N) − time(N−1))`
`/ (GB × 30 days)`, plus traffic and processing since the last receipt where the
host charges for them (stated as separate terms in the receipt so the account
can check each). Both sides compute it; a receipt whose arithmetic is wrong is
not signed by the other.

### Storage accrues while the person is away

Storage costs money every hour whether or not the person signs anything. So the
chain, not a signature, covers the time after the last receipt:

`claimable at T = charged + bytes × price × (T − time_ms) / (GB × 30 days)`

computed **by the chain at claim time** from the fields of the last receipt.
The account agreed to `bytes` and `price` in that receipt; it agreed to nothing
later, and nothing later is needed. A host that raises its price must get a new
receipt signed at the new price; until then the old price accrues (this
overrides #2331's "a change applies at once" for storage already under a
receipt — **flag**). Traffic and processing do not accrue this way: they are
only what a receipt says.

### On chain

- **Channel** = #2331's deposit: (account, host, app) → `deposit`, `claimed`
  (cumulative, like `charged`), `closing_at` (0 or a time), and the digest and
  sequence of the last receipt presented.
- **To bill**, the host presents the latest receipt. The chain checks the three
  signatures (the host's against `hosts.host_key`, the account's against its key
  roots: both readable by a contract), that `sequence` is not below the one last
  presented, computes `claimable at now`, and moves
  `min(claimable, deposit) − claimed` to the host. One transaction, whatever the
  number of updates since the last claim.
- **Dispute window.** A host could present receipt N when N+k exists with fewer
  bytes (the person deleted files). So a claim is **pending** for a window (a
  day is my proposal; **flag**) during which the account, or anybody for it,
  presents a receipt with a higher sequence; the chain then recomputes from that
  one. A higher sequence always wins; the host loses nothing it was owed. Past
  the window the claim settles. (The account's client does this by itself when
  it sees a pending claim below the receipt it holds.)
- **A host vanishes.** The account asks to close (#2331): after the notice
  period the remainder returns, less what the last presented receipt lets the
  chain compute up to the moment closing was asked. The files are gone unless
  the person kept them elsewhere; that is what a second location is for.
- **A person stops paying.** `claimable` reaches the deposit; the host has the
  credit limit of #2331 on top, recorded only by the host. Past it the host
  stops serving all but reads for a grace period, then deletes. Its last signed
  receipt bounds what it could ever claim.
- **Freed storage.** The rule "the credit goes to the deleter" is for chain
  state. A host's storage is rented by time: deleting stops the accrual from the
  next receipt, and there is nothing to credit. (No "refund to the payer"
  anywhere.)

### What x-files v1 already records

The whole last `RootAck` for each (account, app): the statement with its
sequence, `previous`, bytes, files and time; the account's signature; the host's
time, measured bytes and signature; and byte-milliseconds stored in the month.
Adding receipts adds fields to the host's part (price, cumulative charge) and
the third signature. No stored row has to be rewritten: the chain of `previous`
digests carries on from the update that is there.

### What is decided and built (2026-12-13)

**The host alone draws on what an account paid in advance; no co-signature
per claim.** Built in the `hosts` service and read by `x-files`:

- **The deposit is a row of the token ledger**, not of `hosts`: the address
  `{trustee: hosts, beneficiary: <account>, kind 16, tag: <host>}` in the
  network's token (the tag is the host's account number, as the 64-bit
  number an address's tag is), opened under a standing offer of `hosts` on terms by
  which only the trustee takes out and only the account (and the trustee)
  pays in. **Depositing is the account's own `tokens.transfer`** to that
  address: no action of `hosts`, and nobody else can do it (the token's
  issuer excepted: that is the token's own rule). **On a recallable token
  the token's issuer can move a deposit; a deposit is safe from everyone
  else.** **Which token**: the
  network's, said once by the `hosts` account (`setToken`), for good.
- **`claim(account, app, period, amount, statement)`**, by a registered
  host: moves `amount` from that address to the host. THE LEDGER BOUNDS IT:
  a claim over what is there fails, and nothing lets a host take from
  anywhere else. Kept: per (host, account) the total, and a `claimed`
  event for every claim (the app, the month and the statement digest are
  in it, and it is told to the two of them only: "A claim is its event,
  and no row", below).
- **The host's key** (`setKey`): empty, or a compressed P-256 public key.
  33 bytes that are not a point of the curve are refused (a host with
  such a key is one nobody can verify). Every change is a `keySet(host,
  key, time)` event, and `keys(host)` answers anybody a host's changes,
  the latest first: the key in force is public, and so is when a host
  left an earlier one. A host that unregisters with a key has withdrawn
  it: the same event, with the empty key.
- **Taking it back**: `giveNotice(host)`, then `takeBack(host)` once the
  host's published wait is over (`setNotice`, at most ninety days; the
  wait is fixed when notice is given, and nothing the host does later
  moves it). **The notice protects the host**: it is the time the host
  has to draw what the account has used before the deposit leaves.
  **A new host has no notice in its first seven days**, and seven days
  from its eighth where it said nothing (the row begins with 0 in force
  and the seven days waiting). The reason: `unregister` deletes the
  host's row and nothing remembers it, so a row that began with seven
  days in force would let a host on an hour's notice leave, return in
  the same transaction, and hold whoever paid in under the hour to seven
  days at once. Registering never lengthens a wait at once. In that
  first week whatever the host says but "none" waits seven days from
  when it is said. While an account is no host, a notice to it waits
  nothing and it draws nothing; the deposits, the notices given and the
  caps stay as they were. **A host
  that LENGTHENS its notice does not catch whoever paid in under the
  shorter one**: the longer wait holds only from the notice in force, and
  never less than seven days, after the host said it; until then an
  account gives notice and waits the shorter one, and is told what is
  coming (`deposit.noticeNext`, `noticeFrom`). A shorter notice holds at
  once. **KNOWN LIMIT, by leaving and returning.** The host: one on a
  long notice (thirty days, say) that unregisters and registers again
  (losing its listing, domains, key and candidacy, and all notice for a
  week) can say a longer one that holds after seven days, where
  lengthening it as a host would have waited the thirty. The account:
  during those seven days it gives notice and takes back at once, sooner
  than the thirty days it saw; one that does not look within them is
  held to the new figure from then on. Closing it needs a record that
  outlives the host's row, and there is none. (Another account is
  another host: a deposit is paid to one host account and only that
  account draws it, so an operator under a new name, or a domain claimed
  by another host account, has no deposit and no notice of anybody's
  until an account pays that host anew, seeing its notice.) Meanwhile the
  host still draws what the account owes. `cancelNotice` keeps the deposit.
  **A notice is for what is deposited when it is given**: none is given
  with nothing deposited, and `takeBack` returns that amount less what the
  host drew since; what is paid in after the notice stays until a later
  notice has run out. **And the host does not rely on what is under a
  notice**: `x-files` reads the notice with the balance and counts as paid
  in advance only what the notice will not free (`deposits::relied_on`), so
  nothing new is used against money that is leaving.
- **The grace is the host's own risk.** A host serves an account down to
  `balance + grace` (its `credit_limit`, or its administrator's figure for
  that account, including "no limit") and can only ever collect what was
  deposited.
- **What is owed does not start again with a month.** `x-files` keeps what
  every closed month cost, adds the open ones, and takes off what the host
  drew on chain: `owed`. Reads and relay credentials stop while `owed >
  balance + grace`; nothing is deleted. The figures are in the refusal, in
  `Stats` and in the signed statement, so the Resources page shows what is
  left.
- **The account's cap** (decided 2026-12-13 under the standing rule "pick
  a default, make it a setting"; it can be reversed before this lands):
  **the most one host may draw from one account's deposit in one calendar
  month**, set by the account (`setCap(host, cap)`, the token's smallest
  unit), kept per (account, host) with what was drawn this month. The
  chain refuses a claim that would take the month's total above it.
  - **Which month**: the month of the block that takes the claim (UTC),
    NOT the month of use the claim names. The month a claim names is the
    host's own word; a cap on that would be drawn once for every month a
    host cared to name. So a host that claims December's use in January
    draws it under January's cap, and a host that lets months pile up
    draws them a cap at a time.
  - **No cap, no deposit.** Paying in is the account's own transfer in
    the token ledger, which `hosts` is not asked about and cannot refuse.
    So the rule is kept where `hosts` and the host's node stand: with no
    cap (or a cap of nothing) `claim` is refused, and `x-files` counts
    none of what is at the address as paid in advance
    (`deposits::counted`). Such a deposit is the account's money sitting
    at an address: it buys nothing until the cap is set, and comes back
    by notice like any other. A deposit step in Home (not built here)
    is to put `setCap` in the same transaction as the transfer, so that
    nobody meets the state in between. There is no path for deposits
    made before this: on scratch chains they are made again.
  - **Raised at once**, by the account. **Lowered from the next month**:
    the host was promised this month's. That is simpler than a notice
    rule and needs no figure from the host. Nothing (0) is a lower cap
    like any other: from the next month the host draws nothing. Raising
    (or the same figure again) withdraws a lowering that has not begun.
  - **What Home proposes**: the host's posted price for keeping the
    person's whole quota for a month, and a quarter more
    (`deposits::proposed_cap(storage_price, quota_bytes)`), shown and
    editable at the deposit and in Settings. The chain knows only the
    figure the person set.
  - **Told** with the deposit, to the two parties only: `cap`, `capLower`,
    `capLowerFrom`, `month`, `drawnThisMonth`. The terminal view shows the
    signed-in account's cap under each host it lists. `setCap` emits no
    event (the row is the record; nothing follows caps over time).
  - **It still holds if receipts come later** (below): a receipt bounds
    what a claim may be FOR; the cap bounds what leaves in a month
    whatever the claim is for. `claim` checks it before anything else it
    would then check.
- **What bounds what a public file can cost its owner**: the deposit and
  the grace in all, and the cap in any one month.

**What a claim that names a statement lets a third party check, and what
it does not.** A claim on chain says: this host drew this much from this
account for this app's use in this month, and names
`sha256(tag ‖ pssz(statement))`, the digest its key signed. Somebody the
account hands the signed statement to can check, with nothing but the
chain: (1) the statement is signed by the host's key on chain; (2) its
digest is the one the claim names; (3) the statement's own `charge` is
what its numbers give at the prices in it (`charge_of`), and those are the
host's prices on chain at the block it names; (4) the sum drawn against
that month (the chain's row) is or is not more than that charge. So **an
over-claim against the host's own signed word is provable to anyone**. What
nobody but the two parties can check is whether the statement's NUMBERS
are true: bytes stored follow from the roots the account itself signed
(provable), but bytes read by others from its public files and bytes
relayed are the host's own count. And a host may name a digest of nothing:
then the account can show that no statement it was given has that digest,
which proves only its own word against the host's.

**The account's remedy for a claim it disputes is therefore, honestly:**
the public record (every claim, with its month and digest), its review of
the host, and leaving (notice, then taking back what is left). Nothing on
chain gives money back. That is the price of "host only": it is one
transaction per claim and needs the account for nothing; a host that
abuses it loses the deposit's remainder after the notice and its name.
What limits the damage is the account's cap (no more than it leaves in a
month, however much is deposited), and that an account can lower it and
give notice in the same sitting.

**Who pays for a read** (`XFILES.md`, "Who may read a file"): a public
file's owner, for everybody's reads; at the two other levels the reader
(our reading; one line to flip). The read level and sealed/unsealed are
stated separately in the UI. Files shared at any level are not encrypted:
a conforming host discloses them only to who the owner said, but a host
running modified software could read them, and what is open to mirror may
leak (`XFILES.md`).

**The relay** is accounted per account under the app whose session asked
for the credential: `home` when the dock holds the session and hands
servers to apps (`dock.peer.iceServers()`). No "on behalf of" field: a
statement then says only what the host can itself know (which session
asked), and nothing a caller could put a false name in. A host's relay is
ONE source of servers among any the person configured; a host that offers
none is a normal host.

**Not built**: receipts co-signed by the account (below: now an option for
later, not the way a host is paid); a share of a deposit to anybody but the
host; the Resources page's top-up through the wallet (the hooks are listed
for the page's builder).

### Open (the owner's)

1. Which reading of "triple signed".
2. Whether a price change needs the account's signature for storage already
   kept (above), or applies at once as #2331 says.
3. The dispute window's length; whether a host sets its own notice period (#2331 §7.8).
4. Whether traffic and processing are charged at all for files, or only storage.
5. One channel per (account, host), or per app as the trees are.
6. Whether a channel is #2325's escrow (#2331 §7.7).

Where a proof would slot in for a light client: today a client reads the host's
row and an account's roots as an ordinary query from its own network node and
trusts that node. A client that does not would ask the same two rows with a
proof against a block header it has verified (the relay's `merkle` service
gives such proofs for the bridge); nothing in the records above changes.

---

## B. A host becomes a producer (design only)

The owner's words: *"Each host can ask to become a Producer and the Producers
must each vote on a host, 2/3+ of Producers who vote on a Host allow it to
become a producer; when the host accepts the nomination; then the consensus set
grows."*

### What the chain has today (`packages/system/Producers`)

- The set is changed only by the producers' own decisions, each sent by a
  producer's own account (gofractally/psibase#2484): `propose(change)` opens a
  decision with the sender's yes, `vote(id, vote)` votes on it, `withdraw(id)`
  takes it back. The kinds of change: `Admit(name)`, `Remove(name)`,
  `Set { bft, producers }` (the whole list and the form), `MaxProducers(n)`
  (default 13). A change is made by the vote that reaches `floor(n/2)+1` of the
  producers in force under CFT, `floor(2n/3)+1` under BFT, the same number
  `producers+3` (strong) needs of them. No action sets the set from outside:
  `setProducers` is the chain's first block's and is refused after it.
- A producer must first be a **candidate**, and a key it has must be a
  **proven key** (`regCandidate(endpoint, claim, proof)`: a signature by the
  block-signing key over the account and the claim). `Admit` takes the key as
  registered when it is made, and adds to the set as it is then, so two open
  decisions do not undo each other. `Set` replaces the whole list and is the
  wrong tool for one admission.
- The change takes effect through the joint-consensus mechanism: both the old
  and the new set must commit the block that carries it.

### What is built (counting only)

`hosts.askProduce()` (a registered host that is not a producer; opens a
seven-day window), `hosts.voteHost(host, admit)` (a current producer; replaces
its earlier vote), `hosts.acceptNom()` (the host, once the count admits it),
`hosts.withdraw()`. `admission::tally` is the arithmetic, with tests. **Nothing
here calls `producers`.** After `acceptNom` the row says "accepted", and the
producers admit the host with a decision of their own
(`producers.propose(Admit(host))`) as they do today.

### How it could be done safely

Step by step, each a transaction:

1. The host **registers as a candidate** in `producers` with its block-signing
   key and its proof (exists). `askProduce` should refuse a host that has not
   (not built: one read of `producers`' candidate table).
2. `askProduce`. Producers vote in `hosts`.
3. When the count admits and the host accepts, `hosts` calls
   `producers` to admit the host. For that, `producers` must accept `hosts` as
   a sender for **that one change** (a change in `Producers`: today a change
   is made only by its producers' votes). That is the whole of the new trust:
   a bug in `hosts`' counting becomes a way into the consensus set.

### What is missing, with a proposal for each — TO DECIDE

1. **Participation.** "2/3+ of producers who vote" with no floor lets one voter
   admit a host. *Proposed and built into the count:* at the close, at least
   `floor(2n/3)+1` of the current producers must have voted, **and** more than
   two thirds of those who voted said yes. Decided early only when no later
   vote could change it (yes > 2n/3 of all; or no ≥ n/3 of all). With 13
   producers: 9 must vote and 7 of 9 must say yes. This is close to "2/3 of all"
   on purpose: the set that admits should be at least the set that could have
   voted the same change through `producers+3` under BFT.
   "2/3+" is read as *more than* two thirds (#2331 §2b says the same).
2. **Whose vote counts.** A vote counts only while its account is a producer
   (built: counted against the set at the moment of counting). The set can
   change during a window; the count uses the set at acceptance.
3. **Window.** Seven days (built, a constant). Asking again starts over.
4. **Removal.** Nothing is built. Proposed: the same vote in reverse
   (`askRemove(host)` by any producer, same quorum, no acceptance needed), plus
   the host leaving by itself. The change `Remove` exists. A host that unregisters
   from `hosts` while a producer should be refused until it has left the set.
5. **Key registration.** As (1) above: candidate first. Under aggregated
   finality (#2399) also `regFinality`.
6. **Thresholds as the set grows.** CFT tolerates `floor((n−1)/2)` crashed
   producers and **no** dishonest one: growing a CFT set by admission by vote is
   safe only among parties that trust each other not to equivocate. BFT needs
   `n ≥ 3f+1`; going from 3 to 4 raises f from 0 to 1, from 6 to 7 raises it to
   2. A chain meant to admit strangers must be BFT **before** it admits the
   first one; the switch (a `Set` with `bft`) is a decision of the existing set and
   is not automated here. `maxProds` (13) caps the set: an admitted host beyond
   it must be refused at `askProduce`, or a seat must be freed first.
7. **Rate.** One admission at a time: a second `Admit` while a change of
   set is pending should wait (Producers checks `consensus.next`).

### Risks

- **Capture.** A third of the producers can block any admission; two thirds can
  admit anyone, including accounts they control, until they hold any threshold.
  That is true of the producers' own decisions today; a vote here makes it
  easier to do politely.
- **Liveness.** Each admitted producer that then goes offline lowers the margin.
  Under BFT with n = 4 one offline producer leaves no slack.
- **Sybil hosts.** A host account is cheap; a listing proves nothing about an
  independent operator (the owner's own comment on #2331). The vote is the only
  gate, which is why the participation floor matters.
- **A wrong count.** If `hosts` is given the right to admit a producer, its
  code becomes consensus-critical: it should then be a system package with the
  review that implies, or the last step should stay a staged transaction.

**No consensus set was changed in building or testing this.** The chain tests
check that the set is the same before and after (`asking_to_produce`).

---

## An account's hosts, and the counts

Each account has one public ordered list (`hosts.setMyHosts`, at most 5,
registered hosts only, none twice). Each host has `listed` (accounts that list
it) and `primary` (accounts whose first it is), adjusted in the same action, so
they are exact.

- **A host that unregisters: lazy.** Lists are not rewritten (it would take one
  write for each account that lists it, paid by the host that leaves, or left
  undone). Counts are kept by name and count lists, so they stay exact; queries
  leave an account that is no host out of lists and rankings; the next change
  of a list cannot keep it. A host that registers again finds the lists that
  still name it. Cost at unregistering: nothing beyond its own rows.
- **The counts are per account, and accounts are cheap.** Anyone can make
  accounts and list a host. Nothing weights a vote today. What the tree has
  that could: the fuel an account has bought (`vserver`), an invite chain
  (`invite`: who invited whom), a deposit with the host (part A: an account
  with a funded channel is a paying customer), Favor's good will. A deposit
  with the host is the natural one. **Not built.**
- **Relation to "my host list is kept in local storage".** My reading, to
  confirm: the public list is the person's hosts for Files' roots too, on every
  device; a device may add **extras** kept only in that browser's storage (a
  host used on this device without declaring it publicly). A new device knows
  the public list and not the extras. This differs from the standing rule that
  settings live in Files, sealed: the owner asked for local storage here.

---

### Who is told what of an account (built 2026-12-13)

What the query service (`hosts+1`) answers about ONE ACCOUNT:

| Question | The account itself | The host named | Any other signed-in account | Somebody not signed in |
|---|---|---|---|---|
| `deposit(account, host)`: where it pays (`trustee`, and `kind` and `tag` as the token ledger's `Kind` and `Tag` scalars: the tag is the host's account number, its decimal digits in text), what was drawn in all, its notice, its cap and what was drawn this month | answered | answered | REFUSED | REFUSED |
| `drawn(account, host)`: per app and month, the amount and the statement digest | answered | answered | REFUSED | REFUSED |
| `hostsOf(account)`: which hosts it lists | THE WHOLE LIST, IN ITS ORDER | the whole list | the whole list | NOTHING (an empty list) |

A request another app's page passed on is answered as nobody. Reviews stay
public: that is what they are for. The counts a host is listed by
(`primary`, `listed`) stay public: they name no account.

**An account's hosts are PUBLISHED (2026-12-13, the owner: "everyone can
have one or more hosts published on blockchain... these hosts hold their
inbox and outbox"; XFILES.md, "Inbox and outbox").** One who writes to an
account while it is offline tries its hosts in the list's order, and
uses the first that gives it a free inbox slot; where none does, the
notice goes to the chain's own inbox, which every account has. So the
list has to be readable by any account that may write, and it is: whole,
in order, to every signed-in account, as the rows of an account's keys
are. Only the hosts that are registered hosts now are answered. There is
NO one "inbox host", NOTHING to show or hide of the list, and no choice
that makes an account unreachable: what was built for those earlier the
same day (`showHosts`, `setInbox`, `hideInbox`, `inboxOf`, `myShown`,
`myInboxHidden`, and the row's `shown`, `inbox`, `inbox_hidden`) is
REMOVED, not kept beside this. A person who does not want a host known
lists none (and is written to on chain), or keeps that host as an extra
on a device. Nothing of deposits is told by this.

The plugin: `hosts_of(account)` for any app's plugin, signed in;
`set_my_hosts` for the Hosts app's own page, or the person's own terminal
(`psicl call` counts as the app's page). The page that edits the list (not
built here) is to say, where the list is edited: "Signed-in accounts can see this list."

**The events' shape is to be final when this lands.** The chain's
package service refuses a package whose event has FEWER fields than the
installed one ("fields were removed"). Nothing of Hosts was ever
released, so no chain holds an older shape; but once Hosts is on a real
chain an event's fields can only be added to. No event field is to be
changed again on this branch without the coordinator being told.

**A claim is its event, and no row** (the landing review's S4, ordered by
the coordinator). `claimed(host, account, amount, total, time, app,
period, statement)` is the whole record of a claim: the app, the month it
is against and the digest of the statement the host's key signed are in
it. A claim cannot be taken back, so it is a finished record when it is
made, and by the owner's rule a finished record is an event and not a
row: `ClaimTable` (a row for every app and month a host named, never
deleted) is gone, and the three tables after it moved down one number
(`Claimed` 9, `Notice` 10, `Cap` 11; a Hosts database of before is not
carried). `drawn(account, host)` reads the events (the host's latest 400
claims on that account, found by the index on (host, account) the
package asks the event reader for when it is installed), adds up each
(app, month) and gives the statement named last. The events are PRIVATE
(`#[event(history)]` with no `public`): the chain's event reader answers
them to `hosts` and `r-hosts` only, its `/sql` door to a node's
administrator only, and `r-hosts` tells them to the account and the host
(`party`). Nothing pushes them to anybody.

**What this means for the apps.** Whatever finds a person through their
host (Profiles' "Hosts" on a profile, Chat's introductions, the inbox)
reads `hostsOf(peer)` signed in and gets the list; a page nobody is
signed in to gets nothing.

**The honest limit.** This hides an account's deposits and what was drawn
from apps and from other accounts. IT DOES NOT HIDE THEM FROM WHOEVER RUNS A NODE: the rows
(`MyHosts`, `Claimed`, `Notice`, `Cap`) are chain state, read by any node
whatever this service answers, and the events (`claimed`, `notice`,
`tookBack`) still say which account paid which host how much in all.
Hiding that needs the amounts off chain or blinded, which is another
design and not this one.

## Requests to a host: judged by the requester's profile (owner's input, 2026-12-13; design only)

Peering and hosting are PER HOST. A node registers its identity once,
under an account; then that account asks each host it wants, and pays each
one. A host's operator judges a request by THE REQUESTING ACCOUNT'S PROFILE
and may ask the requester questions. So, wherever a host's operator looks
at a request (the Hosts page and its terminal view, and any list of
`askings`):

- the requester's profile (name, picture, what the Profiles app has) is
  shown beside the request, read from Profiles;
- a "Message this account" control opens the network's mail app (account
  `mail`) or chat app (account `chat`) at that account, THROUGH THE DOCK
  (the dock opens the other app; the page never navigates there itself).

Not built here: there is no request-to-a-host record yet beyond a
producer's asking (`askProduce`); the screens above are the review
track's. What "a request" is on chain (who asks, for what, what is paid
with it) is to be designed with the node set-up wizard.

## Proposals for packages that are not mine

### 1. A shared reviews crate (AppStore and Hosts)

`packages/user/Reviews` (a library crate, no service): what
`Hosts/service/src/reviews.rs` is now, unchanged — `MAX_STARS`,
`MAX_REVIEW_CHARS`, `review_char_ok`, `review_text_ok`, `review_text_typed`,
`stars_ok`, `Bars` (five counters; `count`, `discount`, `reviews`, `sum`,
`tenths`), `average_says`. Rows stay in each service (a table belongs to one
service): `Rating { subject, one..five }` and `Review { subject, account,
stars, time, text }` keyed (subject, account) and (subject, time, account) —
AppStore's are the same bytes with the field named `app`. Query shapes are
AppStore's: `rating(x) { reviews tenths average bars }`,
`reviews(x, first, after) { reviews { account name stars time text }
hasNextPage endCursor }`, `myReview(x)`. AppStore's change: replace its own
copies of those functions by the crate's and `Rating`'s methods by `Bars`.
One difference to keep per service: **who may review** (AppStore: an account
that has the app; Hosts: any account but the host itself, until deposits exist).

### 2. Files' site policy: no change

Withdrawn. Neither `connect-src 'self' *.{{root}}` (every account's site
under the root) nor `'self' x-files.{{root}}` is asked for. No app's page
connects to a host: a request to a host is made by the supervisor's
`/outside.html` for a host on the person's list, under the root or outside
it. The design, what is built and what is missing: `packages/local/XFiles/XFILES.md`,
"Reaching a host: one path, enforced in one place".

### 3. Profiles: show and edit the list; retire "preferred provider"

- Profiles' page shows "Hosts" on a profile: `hosts+1 { hostsOf(account) }`,
  each as its listing's name, linking to `hosts.<root>/host/<account>`. On the
  person's own profile, "Edit" opens `hosts.<root>/mine` (the list is edited
  where its rows are; Profiles sends no action).
- The single "preferred provider" ORIGIN field in Profiles is replaced by "the
  first item of the account's list in `hosts`" → that host's first **verified**
  domain. Changes: **Profiles** drops the field and its action; **Chat**
  (introductions) and **x-intro**'s client read `hostsOf(peer)[0]`, then
  `host(account).domains`, verify the domain (whoami + challenge) and use
  `x-intro.<domain>`; the dock's introducer setting (Home) reads the same.
  One source, and a host that is not verified is never used for introductions.

### 4. Home: approval of outside domains — built on this branch

See the commits under `packages/user/Home/ui/src` and common-lib's dock API
(listed in the report). The rule: an app asks; **Home draws the sheet in its
own words**; the setting is per app and per domain, kept by Home with its other
per-app settings, listed and removable in Home's settings; the app cannot
grant itself. Enforcement: an app's page has no policy that reaches an outside
domain, so the request can only be made by Home, which checks its list.
