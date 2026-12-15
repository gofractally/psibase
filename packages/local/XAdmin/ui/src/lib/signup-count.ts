// HOW MANY NEW PEOPLE THE SIGN-UP ACCOUNT CAN INVITE with what it holds: the sign-up service's own rule (x-signup,
// packages/local/XSignup/src/XSignup.cpp, `tellFunds`), for the one place the page has to say it before the service
// can: Create's summary, where there is no chain yet to ask. After the boot the page computes nothing: Setup,
// Sign-up shows the service's own count.
//
// THE TERMS OF ONE INVITATION ARE THE CHAIN'S, computed from its prices when it runs (the fuel:
// `vserver.std_buffer_cost`; what the invite service keeps: `invite.getGiftCost`). Neither is written anywhere a
// page can read before the chain exists, so the two amounts a chain of this tree's packages has at its start are
// kept HERE, and nowhere else. They are held to the service two ways: test/signup-count.test.mjs reads the rule and
// the constants the two amounts are made of from the services' sources, and the production walk
// (e2e/production-walk.mjs) holds that what the node says after the boot is exactly what this said before it.
// Prices move with use, which is why the screen says "about".
//
// Nothing here reads `window`.

/** One invitation's terms on a new chain, in the smallest units of the network's token (4 decimal places). */
export const INVITE_TERMS = {
    /** The fuel a new account is given: 10.25 PSI. */
    fuel: 102_500n,
    /** What the invite service keeps for the transaction that makes the account: 0.5415 PSI. */
    cost: 5_415n,
} as const;

export interface Covers {
    count: bigint;
    /** What one invitation takes from the account: the fuel, the gift, and what the invite service keeps. */
    each: bigint;
    /** The account's own fuel is what limits the count: a larger balance would not raise it. */
    limitedByFuel: boolean;
}

/**
 * `tellFunds`: (balance + deposit) / (fuel + gift + cost), and not more than the account's own fuel / cost. All in
 * the token's smallest units; `held` is the balance and the deposit together.
 */
export const invitationsCovered = ({ held, fuel, gift, terms }: { held: bigint; fuel: bigint; gift: bigint; terms: { fuel: bigint; cost: bigint } }): Covers => {
    const each = terms.fuel + gift + terms.cost;
    const byFunds = each > 0n ? held / each : 0n;
    const byFuel = terms.cost > 0n ? fuel / terms.cost : byFunds;
    return { count: byFuel < byFunds ? byFuel : byFunds, each, limitedByFuel: byFuel < byFunds };
};
