# Ethereum bridge

Send ETH to the bridge's vault on Ethereum and receive the same amount as a
token here; withdraw to any Ethereum address. Deposits are credited only on
proof that Ethereum finalised them. The vault is held by three independent
signers, two of whom must sign. Development software: not audited, no real
funds.

## What you can do

- **Deposit.** The app describes the Ethereum transaction for your own
  Ethereum wallet, which sends it. When Ethereum has finalised it and its
  proof has been published here, the bridge holds the tokens for you.
- **Withdraw** to an Ethereum address. The amount and the fee are taken from
  what the bridge holds for you (the wallet is asked for anything missing).
  Withdrawals are paid in batches.
- **See** your deposits and withdrawals, the batches and their signatures,
  what the vault holds and what the bridge has issued.

## Who holds the funds

A contract on Ethereum, the vault. It has no owner, no upgrade and no key
of its own: it pays only what **two of three providers** have signed. The
providers are accounts named by this network's signing app, each running
its own signer with its own secret. Neither this app, nor the network's
operators, nor any single provider can move the ETH. If two providers
collude or lose their keys, it can be lost. Who the three providers are on
this network is shown on the app's Bridge screen, under Custody.

## What it trusts

- **Ethereum's finality**, through the Ethereum relay app: a two-thirds
  majority of Ethereum's sync committee.
- **The three providers**, for withdrawals, as above.
- **This network's producers**, as for every app.

## Limits today

- From a browser a proof cannot be published yet; a relayer or the terminal
  client publishes it. Anyone can.
- One unit of the token is 10 gwei: smaller amounts cannot be deposited.
- No key rotation for the vault, and no audit.
