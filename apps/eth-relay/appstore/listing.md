# Ethereum relay

A service other apps use, not one a person opens. It keeps, on this chain,
what Ethereum has finalised: the current sync committee, the latest
finalised checkpoint, and the recent execution blocks under it. An app (the
Ethereum bridge, for example) asks it whether a block is one Ethereum
finalised, and can then prove a receipt or an account in that block.

## How it works

- **Anyone can bring a proof.** A transaction states a fact ("this
  checkpoint is final") and carries the evidence: the committee's BLS
  signature and the hash proofs beneath it.
- **The validator checks the evidence before the action runs.** It is a
  second piece of code in this app (`ethrelay+255`) that reads nothing and
  writes nothing; it only says whether the evidence proves the fact.
- **The relay then checks the fact fits what it already holds**: the same
  network, a committee it already knows, a later slot.

## What it trusts

Ethereum's light-client security: a two-thirds majority of the 512-member
sync committee. Its starting checkpoint is chosen once by whoever sets the
relay up, and must be one they have verified independently.

## What a network has to do

The validator works only after the network's producers have marked it as a
validator (a flag only they can set). Deploying the app does not do that.

## Who holds funds

Nobody: the relay holds no funds and no keys.
