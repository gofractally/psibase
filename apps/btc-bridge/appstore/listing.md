# Bitcoin bridge

Pay bitcoin to an address that is yours alone and receive the same amount as
a token here once Bitcoin has confirmed it. Withdraw to any Bitcoin address;
withdrawals are paid in batches. The coins are held by three independent
signers, two of whom must sign. Development software: not audited.

**This release has no page yet.** The service is deployed and works from the
command line; the page and the terminal view are being rebuilt.

## How it works

- **Deposit.** You ask for a deposit address; it is bound to your account
  for good. When a payment to it is confirmed and its proof published here
  (by anyone), the bridge holds the tokens for you.
- **Withdraw** to a Bitcoin address, with the most you will pay in network
  fees. The amount, that limit and the service fee are locked out of what
  the bridge holds for you.
- **Batches.** The bridge itself fixes each Bitcoin transaction: its inputs,
  payments, fee and change. Two providers sign it; anyone can broadcast it.
  When Bitcoin confirms it, the paid tokens are retired and the unused part
  of your fee limit is yours again.

## Who holds the funds

A Bitcoin wallet that needs **two of three providers'** signatures (native
SegWit 2-of-3). The providers are accounts named by this network's signing
app, each running its own signer with its own secret. Neither this app, nor
the network's operators, nor any single provider can move the bitcoin, and
the providers sign only the transaction the bridge fixed. If two providers
collude or lose their keys, it can be lost.

## What it trusts

- **Bitcoin's proof of work**, through the Bitcoin relay app, from the block
  the relay was started at.
- **The three providers**, for withdrawals, as above.
- **This network's producers**, as for every app.

## Limits today

- No page: command line only.
- Somebody has to bring Bitcoin's headers and the proofs; nobody is paid to.
- No key rotation for the wallet, and no audit.
