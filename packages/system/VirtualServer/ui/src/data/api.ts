// EVERYTHING THE BILLING SCREEN ASKS OF THE WORLD OUTSIDE IT (packages/user/UI-LOOP.md). One place for all a
// person pays: the network itself (fuel for transactions, storage on chain) and each of their hosts (storage,
// transfer, relay), with what was used, what is free, what is prepaid, the price, a statement for each month and a
// way to add to a balance. `dummy.ts` answers with made-up figures; `live.ts` is the network. A method `live.ts`
// cannot answer yet is a request to the back end: its signature here is what is asked for.
//
// (The page that is live today, src/app.tsx, talks to the client plugin directly and is not changed by this.)

/** An amount of PSI, as decimal text ("12.40"). */
export type Psi = string;

/** What the network itself bills: fuel, and the bytes the account keeps on chain. */
export type NetworkBill = {
    /** Fuel left: what transactions are paid from. */
    fuel: Psi;
    fuelUsedThisMonth: Psi;
    /** Refill automatically from the wallet: below `below`, up to `to`. Null: off. */
    autoFill: { below: Psi; to: Psi } | null;
    /** Bytes the account keeps on chain, and the bytes it has reserved room for. */
    storedBytes: number;
    reservedBytes: number;
    /** What reserving one more MB costs now. */
    pricePerMb: Psi;
    /** What giving back one MB credits now. */
    creditPerMb: Psi;
};

export type Usage = { storageBytes: number; transferBytes: number; relayBytes: number };

export type HostBill = {
    account: string;
    name: string;
    domain: string;
    /** The host's node answered when asked for these figures. When false the figures are the last ones known, as of `asOf`. */
    reachable: boolean;
    /** When the figures were taken (milliseconds). */
    asOf: number;
    /** This month so far. */
    used: Usage;
    /** The most the host keeps for the account; 0: no bound said. */
    quotaBytes: number;
    /** PSI per GB kept a month, per GB sent or received, per GB relayed ("" where the host does not relay). */
    prices: { storage: Psi; transfer: Psi; relay: Psi };
    /** What the host lets the account use each month before it bills: the allowance, and how much of it is used. */
    allowance: Psi;
    allowanceUsed: Psi;
    /** What the account has paid ahead to this host, and what is left of it. */
    prepaid: Psi;
    /** Charged against the prepaid balance this month so far. */
    chargedThisMonth: Psi;
    /** At this month's rate, how many days the balance lasts; null: nothing is being charged. */
    daysLeft: number | null;
    /** Days of notice to close the account with the host and have the rest of the balance returned. */
    noticeDays: number;
};

export type Billing = {
    /** The account's PSI that is not fuel and not with a host: what a top-up is paid from. */
    wallet: Psi;
    network: NetworkBill;
    hosts: HostBill[];
};

export type StatementLine = { what: "storage" | "transfer" | "relay" | "fuel" | "chain storage"; quantity: string; price: string; psi: Psi };

/** One month with one payee ("network", or a host's account). */
export type Statement = {
    payee: string;
    /** "2026-11". */
    month: string;
    lines: StatementLine[];
    total: Psi;
    /** How much of the total the allowance covered, and how much came from the balance. */
    fromAllowance: Psi;
    fromBalance: Psi;
    /** The month is not over: the figures are so far. */
    open: boolean;
};

export interface Data {
    billing(): Promise<Billing>;
    /** The months there is a statement for with this payee, newest first. */
    months(payee: string): Promise<string[]>;
    statement(payee: string, month: string): Promise<Statement>;
    /** Adds to the prepaid balance with a host, from the wallet: one transaction. */
    topUpHost(host: string, amount: Psi): Promise<void>;
    /** Buys fuel from the wallet: one transaction. */
    buyFuel(amount: Psi): Promise<void>;
}
