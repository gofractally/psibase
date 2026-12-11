# Bitcoin relay: terms of service

Draft. These terms have not been reviewed by a lawyer or approved by the
owner of this network; they say plainly what the software does and does not
do.

1. **The relay checks headers, not transactions.** It follows the chain of
   block headers with the most proof of work from its starting block. It
   does not validate Bitcoin's transactions or coins.
2. **Its starting block is chosen by whoever sets it up**, once. A wrong
   starting block makes everything after it wrong.
3. **Somebody has to bring the headers.** The relay knows only what has been
   submitted to it. If nobody submits for six hours it is stale, and apps
   that read it stop.
4. **It can pause for good.** A competing chain with more work that would
   undo what an app already relied on, or that is longer than the relay
   follows back, pauses the relay; there is no key that restarts it.
5. **No warranty.** The software is provided as it is, without warranty of
   any kind. It has not been audited.
