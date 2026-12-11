# Ethereum relay: terms of service

Draft. These terms have not been reviewed by a lawyer or approved by the
owner of this network; they say plainly what the software does and does not
do.

1. **The relay follows Ethereum's light-client rules.** It believes what a
   two-thirds majority of Ethereum's sync committee signed as final. It does
   not re-execute Ethereum or check its whole validator set.
2. **Its starting point is chosen by whoever sets it up**, once. A wrong
   starting point makes everything after it wrong.
3. **Somebody has to bring the proofs.** The relay knows only what has been
   submitted to it. If nobody submits, it goes stale and apps that read it
   stop.
4. **It can freeze.** Contradictory finality stops the relay for good; there
   is no key that restarts it.
5. **No warranty.** The software is provided as it is, without warranty of
   any kind. It has not been audited.
