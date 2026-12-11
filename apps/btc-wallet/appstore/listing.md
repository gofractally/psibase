# Bitcoin wallet

Hold, receive and send bitcoin from your account. The keys are made by your
passkey and kept in your vault; this app and the network never see them. It
reads the Bitcoin network from public servers and sends your signed payments
to them. Test networks are marked so test coins are never mistaken for
bitcoin.

## What you can do

- **Receive** to a fresh address each time, as a QR code or text. Native
  SegWit and Taproot addresses.
- **Send** with a fee you choose, and review every output before the vault
  signs.
- **See your activity**: each payment, its confirmations, and a link to a
  public block explorer.
- **Switch network**: Bitcoin, Testnet4 or Signet. A test network shows its
  name beside every amount.
- **Back up**: the recovery phrase is shown by the vault's own page, never by
  this app.

## Who holds the funds

You do. The keys are derived in your vault from your passkey. Nobody else,
including the people who run this network, can spend or recover them. If you
lose both your passkey and your recovery phrase, the bitcoin is lost.

## What it talks to

- **Your vault** on this network, to derive addresses and to sign.
- **mempool.space and blockstream.info**, public servers run by others, to
  read balances and to broadcast payments. They learn the addresses your
  browser asks about.

It has no service on the chain and keeps nothing there.

## Screenshots

Taken from the app running on a test chain, on Testnet4, by its browser walk
(`tests/browser.mjs`); the coins are test coins.

![The balance and activity of a wallet that has received a payment](img/screenshot-1.png)
![Receiving: an address as a QR code and as text](img/screenshot-2.png)
![A payment that has been sent](img/screenshot-3.png)
