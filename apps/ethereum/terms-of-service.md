# Ethereum bridge: terms of service

Draft. These terms have not been reviewed by a lawyer or approved by the
owner of this network; they say plainly what the software does and does not
do.

1. **Development software.** It has not been audited. Use it only with a
   test network's ETH, or with amounts you can afford to lose.
2. **Who holds the ETH.** ETH you deposit is held by a contract on Ethereum
   (the vault) that pays out on the signatures of two of three named
   providers. The people who run this network do not hold it, and neither
   does this app's account. If two providers sign wrongly, or lose their
   keys, the ETH can be lost.
3. **The token is a claim on the vault**, one unit for each 10 gwei held
   there. It is worth what the vault holds and the providers honour.
4. **Deposits are credited on proof.** A deposit counts once Ethereum has
   finalised it and somebody has published its proof here. Plain transfers
   of ETH to the vault are rejected by the vault.
5. **A withdrawal that has entered a batch cannot be cancelled or
   refunded.** Before that, only you can cancel it.
6. **Fees.** A deposit pays a fee (0.10% by default) split between the
   bridge's treasury and whoever published the proof; a withdrawal pays the
   service fee shown before you confirm. Ethereum's own gas is paid by
   whoever sends each Ethereum transaction.
7. **It can stop.** If the Ethereum relay goes stale or freezes, deposits
   and withdrawals stop until it is current again; a frozen relay has no key
   that restarts it.
8. **No warranty.** The software is provided as it is, without warranty of
   any kind.
