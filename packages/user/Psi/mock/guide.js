// The write-up: how psi works, and why. Every "i" in the app links to a part
// of it, by the part's id.
//
// ABOUT is the issuer's own summary of the design, given by the owner on
// 2026-12-18 to define the token: the owner's words, with spelling and
// grammar corrected as the owner asked, and two phrases as the owner then
// settled them: the signers' "performance bonds" (not "PSI bonds", which
// reads as the auction's bond tokens) and "all BTC on the network" (not only
// what is paid into an auction). It is the first part of the write-up and is shown on
// the terms page. Every other part is PROPOSED text, written for this mock:
// where something has not been decided it says so.
//
// A part's body is a list of blocks: a string is a paragraph; { head } a
// heading inside the part; { list } points; { formula } a rule set apart.

export const ABOUT = [
    "Every blockchain requires a token for internal accounting that is not someone else's liability and that is widely distributed. The gold standard is Bitcoin, whose token supply is distributed by proof of work (POW). POW is evidence that someone, somewhere, consumed real resources: time, talent, compute and energy. In exchange, Bitcoin miners get a token that is not a claim against any of the resources spent to acquire it. Likewise, PSI is distributed on evidence of work: to those who produce blocks, who merge mine with Bitcoin, who mine to encourage faster WebAssembly engines, and who are willing to hold PSI for a long term. PSI can be used to buy fuel, which is consumed in proportion to network usage and provides a market means of rationing scarce resources.",
    "Psinet is intended to be a Bitcoin side-chain. It is secured not only by the Byzantine fault tolerant consensus of 10 block producers but also by the aligned interest of Bitcoin miners, who earn additional mining rewards at almost no extra cost by merge mining Psinet. Once a critical 51% of Bitcoin miners are merge mining, they have a financial incentive to secure and subjectively enforce the Psinet BTC relay node.",
    "PSI is auctioned every day for BTC, which enters the network through a smart contract that serves as a Bitcoin light client. This contract validates the Bitcoin block headers and Merkle proofs for every deposit of Bitcoin to the network. Bitcoin deposited to the network relies on the SmartKey service, which lets any Psinet application create new public keys and then request signatures with those keys. SmartKey signing services are blind to the fact that their signatures are incorporated into a Bitcoin multisig. They are not custodians of the Bitcoin, and they are bound by consensus, and by performance bonds posted in PSI, to sign only what consensus dictates.",
    "100% of the BTC received at auction is used to provide liquidity in the BTC/PSI market. The PSI terms of service make no guarantee that the Bitcoin cannot be hacked, and all BTC on the network, whether paid into an auction or only held there, shall be considered by all parties as nothing more than proof of work, with no promise of repayment or guarantee of redemption. Those holding the keys bear the same liability as other cloud key services, which industry standard limits to the signing fees paid or any performance bond posted.",
];

export const GUIDE = [
    { id: "about", title: "About PSI", issuer: true, body: ABOUT },
    {
        id: "auctions",
        title: "The bond auctions",
        body: [
            "psi sells bonds. A bond is a promise of one psi on a stated day, its maturity. Whoever buys a bond pays less than one psi for it today, and the difference is what they earn for waiting.",
            { head: "The calendar" },
            "The auctions close together, once every full moon. A closing comes every 29.53059 days (2,551,443 seconds, the mean length of the moon's month), counted from the full moon of 24 December 2026, 01:28 UTC. A real full moon can be up to about 14 hours either side of a closing.",
            "At every closing seven auctions close, one for each term: bonds that mature 1, 3, 6, 12, 24, 60 and 120 moons later. Each term sells the same fixed number of bonds at every closing.",
            { head: "The pool" },
            "An auction has no bids and no order book. Each term has a pool. Until the closing, anyone who has accepted psi can pay psi into it, as often as they like.",
            "At the closing the term's bonds are divided among those who paid in, in proportion to what each paid:",
            { formula: "your bonds = bonds for sale × (what you paid ÷ all that was paid)" },
            "So the price of a bond is all that was paid divided by the bonds for sale, and everyone in a pool pays that same price, whenever they paid.",
            "The price shown before the closing is what the price would be if the pool closed at that moment. Every later payment raises it, so the bonds a payment buys can only shrink until the closing.",
            { head: "Two limits" },
            {
                list: [
                    "A payment cannot be taken back. It buys bonds at that closing, at whatever price the pool comes to. Otherwise a large payment could be shown until the last moment and then withdrawn, and the price on the screen would mean nothing.",
                    "A pool takes no more than one psi for each bond it sells. At that it is full, and a payment that would pass it is refused. A bond is redeemed for exactly one psi, so nobody should pay more than one psi for it; and psi never takes in more for a term's bonds than it will owe on them.",
                ],
            },
            "A pool nobody paid into sells nothing.",
            { head: "Where the psi goes" },
            "The psi paid into a pool goes to psi's reserves at the closing. See Reserves.",
        ],
    },
    {
        id: "bonds",
        title: "Bonds and redeeming them",
        body: [
            "A bond is a token of its own, issued by psi and named for the day it matures: psi.b271213 matures on 13 December 2027. Bonds sold at different closings that mature on the same day are the same token.",
            "A bond can be held or sent like any other token. It pays nothing before its day.",
            "From that day on, whoever holds a bond can send it to psi and is paid one psi for it. A matured bond does not expire, and earns nothing more by waiting.",
            "psi pays a redeemed bond out of its reserves. If the reserves do not cover it, psi issues new psi for the rest.",
        ],
    },
    {
        id: "yield",
        title: "Price and yield",
        body: [
            "A bond bought below one psi and redeemed for one psi has earned the difference. To compare terms of different lengths, the app states that gain as a yield a year, compounded:",
            { formula: "yield a year = (1 ÷ price) ^ (365.2425 ÷ days to maturity) − 1" },
            "A 12 moon bond (about 354 days) bought at 0.9405 psi yields about 6.5% a year. A pool that is full, at one psi a bond, yields nothing.",
            "The yields of the seven terms at one closing, side by side, are that closing's yield curve. History shows it for the last closing and the three before it, and each term's yield at every closing.",
        ],
    },
    {
        id: "btc",
        title: "The daily btc pool",
        body: [
            "Apart from the moon, psi sells 70,000 psi for btc every day. btc here is the token of the Bitcoin bridge, issued by the account btc when bitcoin is moved in. No btc on the network carries a promise of repayment or a guarantee of redemption, whether paid into a pool or only held: see About PSI.",
            "A day runs from 00:00 to 00:00 UTC. During it, anyone who has accepted psi can pay btc into the day's pool. When the day ends, the 70,000 psi is divided among those who paid in, in proportion to what each paid, as a bond pool is:",
            { formula: "your psi = 70,000 × (btc you paid ÷ all btc paid that day)" },
            "The pool has no upper limit. A payment cannot be taken back.",
            "A pool fills through its day, so the price shown early in the day is far below the price it ends at. The app shows the price in the psi/btc market beside it: a pool can be expected to end near that price, since anyone can buy wherever psi is cheaper.",
            "What is paid is not kept as btc. See The psi/btc market.",
        ],
    },
    {
        id: "market",
        title: "The psi/btc market",
        body: [
            "When a day ends, the btc paid into its pool goes into the psi/btc market on the exchange (the account ex) as liquidity. Liquidity has two sides, so psi puts psi in beside the btc, and that psi is newly issued.",
            "How much psi is fixed by one rule: the market's price must not move. A market holds btc and psi in some proportion, and that proportion is its price. Adding both in the same proportion leaves the price where it was:",
            { formula: "new psi = btc paid in ÷ the market's price of a psi, in btc" },
            "The exchange issues shares of the market for what is added, and psi keeps them. They are on psi's own account, beside its reserves: Supply shows them under What psi holds and owes.",
            { head: "The first day" },
            "Before the first day there is no market. The first day's pool opens it: once psi has that day's btc and knows the price the pool came to, it makes the market with the btc and as much new psi as that price asks, which is the 70,000 psi the pool sold. The auction's price is the market's first price.",
            { head: "Why" },
            {
                list: [
                    "The btc stays working for the network: it deepens the market where psi is traded, so a trade of a given size moves the price less.",
                    "Selling the btc for psi, or psi for btc, would move the price. Adding both sides in proportion does not.",
                    "The new psi is not spent. It sits in the market against the btc, and psi's shares are a claim on both.",
                ],
            },
            { head: "What the shares stand for" },
            "A share of a market is a share of whatever the market holds. When traders buy psi from the market it holds less psi and more btc; when they sell psi to it, the other way about. So the btc and psi that psi's shares stand for move with the price, and are not simply the sums of what was put in.",
            { head: "The supply" },
            "The psi issued beside the btc is on top of the 70,000 psi sold. On a day the pool ends at the market's price that is another 70,000 psi: more when the pool ends above the market's price, less when below.",
            { head: "Not decided" },
            "The fee of the market that the first day opens.",
        ],
    },
    {
        id: "reserves",
        title: "Reserves",
        body: [
            "The psi paid for bonds is kept by psi as reserves. Two things are paid out of them: bonds that are redeemed, and the budget.",
            "Both are paid out of the reserves first. Only what the reserves do not cover is newly issued, so new psi is made for these only when psi has to pay more than it has taken in.",
            { head: "Cover" },
            "Cover is the reserves as a share of what is owed on the bonds not yet redeemed. Because the budget draws on the reserves too, cover is usually well under 100%: the rest of what is owed is issued as those bonds are redeemed.",
            "Cover can pass 100%, when the reserves hold more than all that is owed. The meter then stretches to the reserves, and a mark shows where 100% is.",
            { head: "Selling bonds to cover the budget" },
            "If the bonds sold in a month bring in as much as the budget pays out and the bonds falling due take, no new psi is issued that month. The spending has not gone away: it is put off to the day those bonds mature, with the yield added. Whether and how the number of bonds for sale should follow the budget is not decided.",
        ],
    },
    {
        id: "budget",
        title: "The budget",
        body: [
            "The budget is how psi is paid out. It is a list of lines. A line is an address and a rate: so much psi a day to that address. An address is written {who holds it, for whom, on what terms}, as everywhere in the token service.",
            {
                list: [
                    "Producers, {producers, producers, 0}: 70,000 psi a day.",
                    "Bitcoin miners, {minebtc, minebtc, 0}: 70,000 psi a day.",
                    "New users' faucet, {minewasm, minewasm, 0}: 7,000 psi a day.",
                    "Sold for btc: 70,000 psi a day, through the daily btc pool.",
                ],
            },
            { head: "Pokes" },
            "A line builds up by the second. Nothing moves until the budget is poked: a poke pays every line what has built up since the poke before, out of the reserves first and newly issued for the rest.",
            "Nobody has to be asked to poke. The producers' contract pokes when it wants to claim what is theirs.",
            { head: "Producers" },
            "psi pays the producers one address. How that psi is divided among them is decided by the producers' own contract, which they control together. To psi that is their internal decision.",
            { head: "Bitcoin miners" },
            "minebtc is the contract for merged mining with bitcoin: miners of bitcoin submit proofs of their work to it. Each day's 70,000 psi is divided among the proofs submitted that day.",
            "The work asked of a proof is set again every 60 minutes so that proofs arrive about once a minute: if more than 60 came in the hour, more work is asked; if fewer, less.",
            "Not decided: whether a proof made when more work was asked counts for more in the day's division. In this mock every proof counts the same.",
            { head: "New users' faucet" },
            "minewasm is a second mining contract, using the network's own wasm algorithm. It pays for work that a faster WebAssembly engine does better, so it rewards making those engines faster; and it is a faucet, a way for someone new to earn a first psi without buying any.",
            "Its 7,000 psi a day is divided every 7 minutes. Each window's part, about 34 psi, goes to the shares submitted in that window, in proportion. The work asked of a share is set to bring one share every 15 seconds, 28 a window.",
            { head: "Sold for btc" },
            "See The daily btc pool and The psi/btc market.",
        ],
    },
    {
        id: "supply",
        title: "Supply",
        body: [
            "Supply counts every psi issued or promised, and says where each is:",
            {
                list: [
                    "Liquid: held by accounts and free to send.",
                    "Locked in bonds: what the bonds not yet redeemed will pay, one psi each, and the psi sitting in this moon's pools.",
                    "Locked in fuel: paid in as fuel, for the use of the network's resources.",
                    "In the psi/btc market: the psi that psi's own shares of the market stand for today.",
                    "Retired: destroyed for good.",
                ],
            },
            "A bond is counted as the one psi it will pay, because that psi is promised. What psi itself holds in reserves is in no part: it is in nobody's hands, and it is spent before anything new is issued.",
            { formula: "issued or promised = ever issued + owed on bonds − reserves" },
            "There is no most that can ever exist. New psi is issued for three things only: to redeem a matured bond and to pay the budget, each only where the reserves do not cover it, and to stand beside the btc that goes into the psi/btc market.",
        ],
    },
    {
        id: "mock",
        title: "What this mock assumes",
        body: [
            "This release is a mock. Every figure is sample data from a fixed seed, nothing pressed reaches the chain, and a reload starts over. These are placeholders, not decisions:",
            {
                list: [
                    "1,000,000 bonds for sale in each term at every closing.",
                    "The amounts in fuel and retired, and other accounts' part of the psi/btc market.",
                    "The budget is shown as a page of psi; whether it is a service of its own is not decided.",
                    "One poke pays every line.",
                    "psi is accepted at the foot of its terms page and nowhere else. Paying into a pool accepts that pool's bond.",
                ],
            },
        ],
    },
];
