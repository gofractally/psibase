# PSI Bond Terms

- **Token:** {name}
- **Issuer:** the account psi, which runs the psi service
- **Matures:** {date} (UTC)
- **Pays:** one PSI for each bond, from the day it matures

The token's settings on the chain and the rules of the psi service are what the network enforces. This document describes them and adds no promise of its own.

## 1. Issue

- Only psi issues this bond.
- It is issued after a bond pool has closed, to an account that paid PSI into that pool and takes its share of the pool's bonds as tokens.
- A pool divides the bonds it sells among those who paid in, in proportion to what each paid, and takes at most one PSI for each bond.
- Bonds sold at different closings that mature on the same day are the same token.

## 2. Redemption

- From the day it matures, an account that holds the bond at psi may have it retired, and is paid one PSI for each bond.
- That PSI is paid out of the issuer's reserves first, and in newly issued PSI for what the reserves do not cover.
- Before that day psi pays nothing for the bond.
- A matured bond does not expire, and earns nothing more by waiting.

## 3. No interest

The bond pays no interest. What its buyer gains is the difference between the price paid for it and one PSI.

## 4. Holding and sending

The bond can be held and sent like any other token. It is redeemed by whoever holds it at psi on or after the day it matures.

## 5. The PSI it pays

The bond is redeemed in PSI and in nothing else. The PSI Token Terms apply to the PSI it pays.
