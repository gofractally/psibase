# Escrow: what needs your answer

Each line: the question, what is built, the alternative. The design is `DESIGN.md`;
what you have already decided is there and in gofractally/psibase#2410.

1. **Refund in part as well as release?** Built: yes, `refund(amount)`, 0 for all, like
   `release`. Alternative: a refund is always the whole of what is held.
2. **A fee for the agent?** Built: none. Alternative: a share or a fixed amount named
   at opening, paid at `resolve`.
3. **May an agent unregister while it has open tickets?** Built: yes; it only stops new
   tickets and the agent still resolves the ones that name it. Alternative: a count of
   open tickets per agent (one more row read and written at every opening and closing)
   and a refusal while it is not zero.
4. **"Unless M files a dispute before hand."** Built: after the expiry the buyer can no
   longer dispute; the seller's claim is stopped by a dispute filed by either side
   before it. Alternative: the buyer may dispute until the seller has actually claimed.
5. **One `term` per ticket.** Built: the buyer chooses one duration at opening (1 second
   to 365 days, default 14 days). It is the time until the seller may claim what is
   held, and the time the seller has to collect what was released, counted from the
   LAST payment into its released row (each release starts it again). Alternatives: two
   durations; the collection time counted from the first release; fixed by the escrow.
6. **Where a refund goes.** Built: the buyer's own released row `{escrow, buyer, 17,
   ticket}`, never its balance (a balance that asks would hold it as a waiting transfer;
   one that rejects would make the refund, or the agent's resolution, fail). Nothing is
   ever taken back out of the buyer's row. Alternative: straight to the buyer's balance.
7. **The ticket's row stays until the seller has collected** and somebody sends
   `finish` (the site does, with the collecting transfer). The escrow is not told of a
   beneficiary's withdrawal. Alternative: remove the row when nothing is held, and keep
   the collection deadline somewhere else (there is nowhere else today).
8. **No amount in the ticket.** Built: the escrow reads the held row at every step,
   though it moved the amount itself at opening (the seller may add to the row, the
   issuer may take from it, and a stored amount costs a write per partial release).
   Alternative: store what is held and refuse when the row disagrees.
9. **What the agent sees before a dispute.** Built: that it is the named agent of the
   ticket (id, buyer, seller, token, expiry); no amounts, no memos, no events. From the
   dispute on: the ticket's whole history and everything until it is finished.
   Alternative: nothing at all before a dispute.
10. **The live notice after a funded step goes to all the ticket's readers**, not only
    to those the token service's own event missed. Alternative: only to those, with the
    escrow's pages also listening to the token service.
11. **Ticket ids are the client's UUIDs, so an id can be asked for again.** Built: an
    id is refused while a ticket has it or while an earlier deal's funds wait under it
    (its held row, or the new seller's released row). Alternative: never reuse an id (a
    row per finished ticket, kept for ever), or an id that commits to the parties.
12. **A token whose issuer takes a fee out of the address funds leave**: "release all"
    fails (all is no longer there), a part that leaves room works. Built: nothing
    special. Alternative: on such a failure retry with what is left (needs a way to
    learn the fee).
