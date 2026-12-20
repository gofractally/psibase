# PSI Token Terms

- **Token:** psi
- **Issuer:** the account psi, which runs the psi service
- **Use:** fuel, the charge for what an account's transactions use of the network's resources

The token's settings on the chain and the rules of the psi service are what the network enforces. This document describes them and adds no promise of its own.

## 1. About PSI

### 1.1 A token distributed on evidence of work

Every blockchain requires a token for internal accounting that is not someone else's liability and that is widely distributed. The gold standard is Bitcoin, whose token supply is distributed by proof of work (POW). POW is evidence that someone, somewhere, consumed real resources: time, talent, compute and energy. In exchange, Bitcoin miners get a token that is not a claim against any of the resources spent to acquire it. Likewise, PSI is distributed on evidence of work: to those who produce blocks, who merge mine with Bitcoin, who mine to encourage faster WebAssembly engines, and who are willing to hold PSI for a long term. PSI can be used to buy fuel, which is consumed in proportion to network usage and provides a market means of rationing scarce resources.

### 1.2 A Bitcoin side-chain

Psinet is intended to be a Bitcoin side-chain. It is secured not only by the Byzantine fault tolerant consensus of 10 block producers but also by the aligned interest of Bitcoin miners, who earn additional mining rewards at almost no extra cost by merge mining Psinet. Once a critical 51% of Bitcoin miners are merge mining, they have a financial incentive to secure and subjectively enforce the Psinet BTC relay node.

### 1.3 Bitcoin on the network

PSI is auctioned every day for BTC, which enters the network through a smart contract that serves as a Bitcoin light client. This contract validates the Bitcoin block headers and Merkle proofs for every deposit of Bitcoin to the network. Bitcoin deposited to the network relies on the SmartKey service, which lets any Psinet application create new public keys and then request signatures with those keys. SmartKey signing services are blind to the fact that their signatures are incorporated into a Bitcoin multisig. They are not custodians of the Bitcoin, and they are bound by consensus, and by performance bonds posted in PSI, to sign only what consensus dictates.

### 1.4 Liquidity, and what is not promised

100% of the BTC received at auction is used to provide liquidity in the BTC/PSI market. The PSI terms of service make no guarantee that the Bitcoin cannot be hacked, and all BTC on the network, whether paid into an auction or only held there, shall be considered by all parties as nothing more than proof of work, with no promise of repayment or guarantee of redemption. Those holding the keys bear the same liability as other cloud key services, which industry standard limits to the signing fees paid or any performance bond posted.

## 2. The issuer

PSI is issued by the account psi, which runs the psi service, and by nobody else. The service's settings are public and are shown in the psi app: how many bonds each pool sells, how much PSI is sold for BTC each day, and the lines of the budget. Only the account psi can set them.

## 3. How PSI is sold and paid out

### 3.1 Bond pools

- At every full moon seven pools close, one for each term: bonds that mature 1, 3, 6, 12, 24, 60 and 120 moons later.
- Until a pool closes, anyone may pay PSI into it, as often as they like.
- **A payment cannot be taken back.**
- When a pool closes, the bonds it sells are divided among those who paid in, in proportion to what each paid. Everyone in a pool pays the same price for a bond.
- A pool takes at most one PSI for each bond it sells.
- A pool nobody paid into sells nothing. The bonds it had for sale are added to the next pool of the same term.
- The PSI paid into a pool goes to the issuer's reserves.

### 3.2 Bonds

- A bond is a token of its own, issued by psi and named for the day it matures. Each bond has terms of its own.
- From that day, whoever holds a bond at psi may redeem it for one PSI. Before that day it pays nothing.
- A bond pays no interest. What its buyer gains is the difference between the price paid and one PSI.

### 3.3 The daily BTC pool

- Every day a set amount of PSI is sold for BTC. During the day anyone may pay BTC into that day's pool.
- **A payment cannot be taken back.**
- When the day ends, the day's PSI is divided among those who paid in, in proportion to what each paid.
- A day nobody paid into sells nothing. Its PSI is added to the next day's pool.

### 3.4 The budget

- The budget is a list of lines. Each line pays a set amount of PSI a day to a set address.
- A line builds up by the second and is paid when anyone asks for it to be.

### 3.5 Reserves and new PSI

Redeemed bonds, the lines of the budget and the PSI sold for BTC are each paid out of the issuer's reserves first. PSI is newly issued only for what the reserves do not cover.

## 4. Accepting these terms

An account accepts these terms when it accepts PSI in the psi app, and whenever it pays into a pool.
