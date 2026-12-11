# Bitcoin Wallet

A wallet for bitcoin that only you control. It is a page: there is nothing
to install, and no company holds your coins.

## What you can do

- **Receive.** The wallet shows an address and its QR code. Each payment
  can have a fresh address.
- **Send.** Enter an address and an amount, choose how fast it should
  confirm, and read the review before you approve: what is sent, to whom,
  and the network fee.
- **Follow a payment.** Every payment in and out is listed with its
  confirmations. Open one to see where it came from and where it went.
- **Speed up a payment** that is waiting, by replacing it with one that
  pays a higher fee.

## Your keys

Your keys are kept in your vault on this network, on your own device. The
wallet asks the vault to sign; it never sees a key, and neither does
anybody else. A reminder asks you to make a backup: without it, a lost
device is a lost wallet.

## Addresses and networks

- Two kinds of address: **Standard** and **Taproot**. You choose which you
  receive with; the wallet finds your coins in both.
- Bitcoin itself, and test networks for trying things out. Test coins are
  always labelled as test coins.

## Where the numbers come from

Balances, payments and fee rates are read from public Bitcoin data
servers (`mempool.space` and `blockstream.info`), and a payment you send
is handed to them to pass on. They see the addresses the wallet asks
about. They can never move your coins.

## Good to know

- This wallet is on the Bitcoin network. It does not hold tokens of this
  network: that is the Wallet app.
- It opens in a tab of its own, never inside another page.
