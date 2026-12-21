// The write-up: how psi works, and why. Every "i" on the page links to a part
// of it, by the part's id.
//
// It says what the service DOES, with the figures the plugin answers (how
// many bonds a pool sells, how long a moon and a day are on this network),
// and says so where something designed is not built yet. PROPOSED TEXT: it
// was written with the app, from the owner's decisions, and the owner has
// not read it. The issuer's own summary, About PSI, is not repeated here: it
// is in psi's terms (the Terms section), which the first part links to.
//
// A part's body is a list of blocks: a string is a paragraph; { head } a
// heading inside the part; { list } points; { formula } a rule set apart;
// { link, to } a link by itself.
import { amount, lengthOf } from "./format";
import { type Config, MOON } from "./model";

export type Block = string | { head: string } | { list: string[] } | { formula: string } | { link: string; to: string };
export type Part = { id: string; title: string; body: Block[] };

/** The token's own terms page, on psi's site: its settings on the chain, with the issuer's text. */
export const TERMS = "/token/psi/terms";
/** Where psi's terms are on this page: the issuer's own words, About PSI among them. */
export const TERMS_HERE = "#terms";

export const guide = (config: Config | undefined): Part[] => {
    const bonds = config ? amount(config.forSale, config.precision) : "a fixed number of";
    const daily = config ? amount(config.btcRate, config.precision) : "a fixed amount of";
    const moon = !config ? "" : config.period === MOON ? "A closing comes once every full moon: every 29.53059 days, the mean length of the moon's month." : `On this network a moon is ${lengthOf(config.period)}: a closing comes that often.`;
    const day = !config || config.day === 86400 ? "A day runs from 00:00 to 00:00 UTC." : `On this network a day is ${lengthOf(config.day)}.`;
    return [
        {
            id: "about",
            title: "About PSI",
            body: ["psi is the network's token. What it is for, how it is given out and what its issuer promises and does not promise are in its terms, with the issuer's own summary, About PSI.", { link: "The terms of psi", to: TERMS_HERE }],
        },
        {
            id: "auctions",
            title: "The bond pools",
            body: [
                "psi sells bonds. A bond is a promise of one psi on a stated day, its maturity. Whoever buys a bond pays less than one psi for it today, and the difference is what they earn for waiting.",
                { head: "The calendar" },
                moon,
                `At every closing seven pools close, one for each term: bonds that mature 1, 3, 6, 12, 24, 60 and 120 moons later. Every closing puts ${bonds} bonds up for sale in each term.`,
                { head: "The pool" },
                "There are no bids and no order book. Until the closing, anyone can pay psi into a term's pool, as often as they like.",
                "At the closing the pool's bonds are divided among those who paid in, in proportion to what each paid:",
                { formula: "your bonds = bonds for sale × (what you paid ÷ all that was paid)" },
                "So the price of a bond is all that was paid divided by the bonds for sale, and everyone in a pool pays that same price, whenever they paid.",
                "The price shown before the closing is what it would be if the pool closed at that moment. Every later payment raises it, so the bonds a payment buys can only shrink until the closing.",
                { head: "The yield" },
                "A bond bought for less than one psi and redeemed for one earns the difference. Said as a rate a year, compounded, so that terms of different lengths can be compared:",
                { formula: "yield a year = (1 ÷ price) ^ (a year ÷ the bond's term) − 1" },
                "It is shown for each pool as it stands, worked out from what was paid and the bonds for sale before the price is rounded, and falls as more is paid in. A year is 365.2425 days.",
                `A yield of 1,000,000% or more is said as at least 1,000,000% (≥1,000,000.00% in a table). A price that is something and under the token's smallest unit is said as less than that unit: <${config ? amount(1n, config.precision) : "0.0001"}.`,
                { head: "Two limits" },
                {
                    list: [
                        "A payment cannot be taken back. It buys bonds at that closing, at whatever price the pool comes to. Otherwise a large payment could be shown until the last moment and then withdrawn, and the price on the screen would mean nothing.",
                        "A pool takes no more than one psi for each bond it sells. At that it is full, and a payment that would pass it is refused. A bond is redeemed for exactly one psi, so nobody should pay more than one psi for it.",
                    ],
                },
                { head: "What nobody bought" },
                `A pool nobody paid into sells nothing, and its bonds are not lost: they are for sale in the next pool of the same term, with that closing's own ${bonds}. So a term nobody has bought for three closings sells three closings' bonds at the fourth, to whoever pays in then. The table says what each pool has for sale and how much of it rolled over. The first payment into a pool settles what it sells; the closing after starts again from its own.`,
                { head: "Where the psi goes" },
                "The psi paid into a pool goes to psi's reserves. See Reserves.",
            ],
        },
        {
            id: "bonds",
            title: "Bonds and redeeming them",
            body: [
                "Once a pool has closed, whoever paid into it takes their bonds. A bond is a token of its own, issued by psi and named for the day it matures: b271213 matures on 13 December 2027. Bonds sold at different closings that mature on the same day are the same token.",
                "A bond can be held or sent like any other token. It pays nothing before its day.",
                "From that day on, whoever holds a bond at psi redeems it for one psi. A matured bond does not expire, and earns nothing more by waiting. Bonds never taken as tokens are redeemed straight from their pool the same way.",
                "psi pays a redeemed bond out of its reserves. If the reserves do not cover it, psi issues new psi for the rest.",
                { head: "Where a redeemed bond's psi goes" },
                "Redeeming is one step. Before anything is sent, your Wallet asks whether to move the psi from psi into your own balance. Say yes, and the psi is in your balance when the redemption is applied. Say no, and the bond is redeemed all the same: the psi is kept for you at psi, under Held at psi, until you take it out.",
                "A Wallet set to accept psi from anyone is not asked: psi pays its balance directly. The psi of a day, bought with btc, is paid the same way.",
                { head: "When they fall due" },
                "Supply shows what psi owes on bonds by the day they mature. Bonds that have matured and are not redeemed can be redeemed at any time; the others fall due closing by closing, as far ahead as the longest term, 120 moons.",
            ],
        },
        {
            id: "btc",
            title: "The daily btc pool",
            body: [
                `Apart from the closings, psi sells ${daily} psi for btc every day. btc here is the token of the Bitcoin bridge, issued when bitcoin is moved in. No btc on the network carries a promise of repayment or a guarantee of redemption: see the terms.`,
                `${day} During it, anyone can pay btc into the day's pool. When the day ends, the day's psi is divided among those who paid in, in proportion to what each paid, as a bond pool is, and each takes theirs into their own balance:`,
                { formula: "your psi = the day's psi × (btc you paid ÷ all btc paid that day)" },
                "The pool has no upper limit. A payment cannot be taken back. A pool fills through its day, so the price shown early in the day is far below the price it ends at.",
                "A day nobody paid btc in sells nothing. Its psi is for sale the next day, with that day's own.",
                { head: "Coming by btc" },
                "Move bitcoin in at the Bitcoin app; then in the Wallet accept btc and take it from the bridge's holding into your balance.",
                { head: "Not built yet" },
                "The btc a day takes in is kept by psi. Putting it into a psi/btc market on the exchange, with newly issued psi beside it at the day's price, is designed and not built.",
            ],
        },
        {
            id: "supply",
            title: "Where every psi is",
            body: [
                "The ring counts every psi issued or promised, in three parts:",
                {
                    list: [
                        "Liquid: psi that exists and is not in psi's own reserves. It is held by accounts and free to send.",
                        "In bonds: what the bonds not yet redeemed will pay. A bond counts as the one psi it pays when it has matured.",
                        "Retired: psi destroyed for good.",
                    ],
                },
                "The reserves are psi's own and are in no part. They are held to pay the bonds, and the bonds are counted.",
                "How much psi was ever issued, and how much of it retired, are the token's own totals. The Wallet says them, to a person who is signed in.",
                { head: "Not counted apart yet" },
                "psi paid in as fuel. Nothing public says how much that is, so it is counted as liquid.",
            ],
        },
        {
            id: "reserves",
            title: "Reserves",
            body: [
                "The psi paid for bonds is kept by psi as reserves. Three things are paid out of them: bonds that are redeemed, the budget's lines, and the psi a day sells for btc.",
                "Each is paid out of the reserves first. Only what the reserves do not cover is newly issued, so new psi is made only when psi has to pay more than it has taken in.",
                { head: "Cover" },
                "Cover is the reserves as a share of what is owed on the bonds not yet redeemed. Because the budget draws on the reserves too, cover is usually under 100%: the rest of what is owed is issued as those bonds are redeemed.",
                "Cover can pass 100%, when the reserves hold more than all that is owed. The meter then stretches to the reserves, and a mark shows where 100% is.",
            ],
        },
        {
            id: "budget",
            title: "The budget",
            body: [
                "The budget is how psi is paid out. It is a list of lines. A line is an address and a rate: so much psi a day to that address.",
                "A line builds up by the second. Nothing moves until somebody asks: anyone can have a line paid what it is due, out of the reserves first and newly issued for the rest. Nobody has to be asked to; whoever a line pays can do it when they want what is theirs.",
                "Only psi itself sets a line. A line set to another address takes what it was due with it.",
                { head: "Not built yet" },
                "The contracts the lines are meant to pay: the producers' own, which divides their part among them; the Bitcoin miners' (merged mining); and the new users' faucet.",
            ],
        },
        {
            id: "held",
            title: "Held at psi",
            body: [
                "Bonds taken from a pool are kept for you at psi, in the token service's own ledger, until you take them out to your balance.",
                "The psi of a redeemed bond, and of a day, goes to your own balance when you say yes to your Wallet. If you say no, it is kept here. See Bonds and redeeming them.",
                "A payment into a pool comes out of your own balance, and the Wallet asks you first: psi cannot take from it otherwise.",
            ],
        },
    ];
};
