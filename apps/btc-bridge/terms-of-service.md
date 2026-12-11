# Bitcoin bridge: terms of service

Draft. These terms have not been reviewed by a lawyer or approved by the
owner of this network; they say plainly what the software does and does not
do.

1. **Development software.** It has not been audited. Use it only with a
   test network's coins, or with amounts you can afford to lose.
2. **Who holds the bitcoin.** Bitcoin you deposit is held in a wallet that
   pays out on the signatures of two of three named providers. The people
   who run this network do not hold it, and neither does this app's account.
   If two providers sign wrongly, or lose their keys, the bitcoin can be lost.
3. **The token is a claim on that wallet**, one unit for each satoshi held
   there. It is worth what the wallet holds and the providers honour.
4. **Deposits are credited on proof**, to the account the deposit address
   was made for, once Bitcoin has confirmed the payment and somebody has
   published its proof here in time. A payment proven too late is not
   credited by this software.
5. **A withdrawal that has entered a batch cannot be cancelled or
   refunded.** Before that, only you can cancel it.
6. **Fees.** A deposit may pay a fee split between the bridge's treasury and
   whoever published the proof. A withdrawal pays the service fee shown and
   the Bitcoin network's fee up to the limit you set; what is not used of
   that limit is given back.
7. **It can stop.** If the Bitcoin relay goes stale or pauses, or somebody
   proves the wallet spent outside these rules, deposits and withdrawals
   stop.
8. **No warranty.** The software is provided as it is, without warranty of
   any kind.
