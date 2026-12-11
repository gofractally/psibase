# Bitcoin relay

A service other apps use, not one a person opens. It keeps Bitcoin's block
headers on this chain, from a starting block onward, and follows the chain
with the most proof of work. An app (the Bitcoin bridge, for example) asks
it whether a block is confirmed, and can then prove that a transaction is in
that block.

## How it works

- **Anyone can bring headers.** Each must link to a block the relay already
  has and carry its proof of work, under Bitcoin's own rules for its
  network: the target, the difficulty changes, the timestamps.
- **A block is confirmed** when enough blocks are on top of it (a number the
  relay is set up with) on the chain with the most work.
- **A fork with more work takes over.** If that would undo a block an app
  already relied on, the relay pauses.

## Networks

Bitcoin, signet and regtest, each with its own rules; a header of one is
never accepted on another. On signet every header also needs the block's
signature by the network's signers.

## What it trusts

Proof of work from its starting block, which whoever sets the relay up must
have verified independently. Headers and inclusion proofs are what a light
wallet checks, not full validation of Bitcoin.

## Who holds funds

Nobody: the relay holds no funds and no keys.
