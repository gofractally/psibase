# Bitcoin: terms of service

Draft. These terms have not been reviewed by a lawyer or approved by the
owner of this network; they say plainly what the software does and does not
do. The app has two parts, and different terms hold for each.

## Your wallet

1. **Your keys are yours.** The keys to your bitcoin are made by your passkey
   and kept in your vault. This app, the network and its operators never hold
   them and cannot move, freeze or recover your bitcoin.
2. **Your recovery phrase is your only backup.** If you lose your passkey and
   your recovery phrase, nobody can restore the wallet.
3. **Payments are final.** A Bitcoin payment that has been sent cannot be
   called back by this app or by anyone else.
4. **Public servers see your addresses.** The app reads the Bitcoin network
   from public servers (mempool.space, blockstream.info) and sends your signed
   payments to them. Those servers learn which addresses your browser asks
   about, and are run by others under their own terms.

## The bridge

5. **Who holds the bitcoin.** Bitcoin you move in is held in a wallet that
   pays out on the signatures of two of three named providers. The people
   who run this network do not hold it, and neither does this app's account.
   If two providers sign wrongly, or lose their keys, the bitcoin can be lost.
6. **The token is a claim on that wallet**, one unit for each satoshi held
   there. It is worth what the wallet holds and the providers honour.
7. **Bitcoin moved in is credited on proof**, to the account the deposit
   address was made for, once Bitcoin has confirmed the payment and somebody
   has published its proof here in time. A payment proven too late is not
   credited by this software.
8. **Bitcoin moved out that has entered a batch cannot be cancelled or
   refunded.** Before that, only you can cancel it.
9. **Fees.** Moving in may pay a fee split between the bridge's treasury and
   whoever published the proof. Moving out pays the service fee shown and
   the Bitcoin network's fee up to the limit you set; what is not used of
   that limit is given back.
10. **It can stop.** If the Bitcoin relay goes stale or pauses, or somebody
    proves the wallet spent outside these rules, moving in and out stops.

## Both

11. **Development software.** It has not been audited. Use it only with a
    test network's coins, or with amounts you can afford to lose.
12. **No warranty.** The software is provided as it is, without warranty of
    any kind.
