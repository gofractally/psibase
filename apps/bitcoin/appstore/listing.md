# Bitcoin

Two things under one name. **Your wallet** holds bitcoin that only you
control: the keys are made by your passkey and kept in your vault. **The
bridge** brings bitcoin onto this network as a token you can use here, and
pays it back out. Moving bitcoin in is a payment from your wallet; moving it
out pays your wallet. Development software: not audited.

## Your wallet

- **Receive** to a fresh address each time, as a QR code or text. Native
  SegWit and Taproot addresses.
- **Send** with a fee you choose, and review every output before the vault
  signs.
- **See your activity**: each payment and its confirmations.
- **Switch network**: Bitcoin, Testnet4 or Signet. A test network shows its
  name beside every amount.
- **Back up**: the recovery phrase is shown by the vault's own page, never by
  this app.

You hold these funds. Nobody else, including the people who run this
network, can spend or recover them. If you lose both your passkey and your
recovery phrase, the bitcoin is lost.

## The bridge

- **Move bitcoin in.** You get a deposit address that is yours alone, and
  pay it from your wallet. When Bitcoin has confirmed the payment and its
  proof is published here (by anyone), the bridge holds the same amount for
  you on this network, less its fee.
- **Move bitcoin out** to your wallet or to any Bitcoin address, with the
  most you will pay in network fees. Payments go out in batches.
- **In progress** shows each deposit's confirmations and each withdrawal's
  batch and signatures. A withdrawal that is in no batch yet can be
  cancelled there.

A Bitcoin wallet that needs **two of three providers'** signatures holds the
bridge's bitcoin. Neither this app, nor the network's operators, nor any
single provider can move it, and the providers sign only the transaction the
bridge fixed. If two providers collude or lose their keys, it can be lost.

## What it talks to

- **Your vault** on this network, to derive addresses and to sign.
- **mempool.space and blockstream.info**, public servers run by others, to
  read your wallet's balance and to broadcast its payments. They learn the
  addresses your browser asks about.
- **This network**, for the bridge: the Bitcoin relay (which blocks are
  confirmed), the signing app (the three providers) and the token ledger.

## Limits today

- The bridge works on the Bitcoin network it was set up on. If your wallet
  is looking at another one, the app says so and offers to switch.
- Somebody has to bring Bitcoin's headers and the proofs; nobody is paid to.
- No key rotation for the bridge's wallet, and no audit.

## Screenshots

Taken from the app running in the dock on a test chain, by its browser walk
(`tests/browser.mjs`); the coins are test coins.

![The wallet and the bridge on one screen](img/screenshot-1.png)
![Moving bitcoin in: a payment from the wallet to your deposit address](img/screenshot-2.png)
![A withdrawal in progress: its batch and signatures](img/screenshot-3.png)
