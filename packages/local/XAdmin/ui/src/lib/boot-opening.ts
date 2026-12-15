// WHAT THE BOOT ITSELF DOES LAST, so that nobody has to do it after ("open sign-up", "pay the sign-up account", "pay
// the miner's pot": the page's wasm, `opening`): decided here, from what the node says and from the packages of the
// boot. The boot's actions carry no authorization, so nothing of it is signed and no passkey is asked for.
//
// A BOOT ACTION THAT FAILS LEAVES A CHAIN THAT CANNOT BE FINISHED, so this is given only where it cannot fail for
// want of something:
//   - THE TOKEN. The network's token is made by the boot (Genesis, `create_token`), and its number is not known
//     to anybody before the chain exists. It is the FIRST token the chain makes, number 1, in a boot whose
//     packages are the ones this tree builds: no other package makes a token in its install or boot script. The
//     walk boots the Production set on every run and holds that the sign-up account was paid in the token the
//     network bills in; a package that made a token before Genesis would fail that walk at Create.
//   - Genesis must be among the packages (no token otherwise); the pot is paid only where Mining is.
//   - The node must have said which account signs up people and with which key (x-signup, GET /inviter): without
//     a key nothing is given, and Setup, Sign-up still does it by hand afterwards.
//
// Nothing here reads `window` (test/boot-opening.test.mjs).

/** The network's token in a boot of this tree's packages, and its decimal places (Genesis: PSI, 4). */
export const BOOT_TOKEN = 1;
export const BOOT_TOKEN_PRECISION = 4;
/** What the page has always offered as the amounts, in whole tokens (Setup, Sign-up; the Faucet). */
export const OPENING_DEFAULTS = { fuel: 1000n, balance: 100000n, pot: 1000000n } as const;

/**
 * THE SIGN-UP ACCOUNT'S NAME. The sign-up service's setting starts as `signup`, an account every chain has and
 * that is nobody's to make; an account the producer's account makes has eight characters or more. Where the node's
 * setting is not a name that can be made, the page sets it to this one before the boot.
 */
export const SIGNUP_ACCOUNT = "signupsvc";
export const canBeMade = (name: string): boolean => /^[a-z][a-z0-9-]{7,17}$/.test(name);

export interface Opening {
    signupAccount: string;
    signupKey: string;
    token: number;
    fuel: bigint;
    balance: bigint;
    pot: bigint;
}

const units = (whole: bigint): bigint => whole * 10n ** BigInt(BOOT_TOKEN_PRECISION);

/**
 * The opening of a boot of `packages` (their names), with the sign-up account the node named; or nothing, with why.
 */
export const openingFor = (packages: readonly string[], inviter: { account: string; key: string } | undefined): { opening?: Opening; why?: string } => {
    if (!packages.includes("Genesis")) return { why: "these packages make no token for the network" };
    if (!inviter || !inviter.key || !inviter.account) return { why: "the node gave no key for the sign-up account" };
    // (The producer's own name, or a name a package holds, is not the sign-up account's to take: the boot would fail.)
    if (!canBeMade(inviter.account)) return { why: `"${inviter.account}" is not a name the producer's account can make` };
    return {
        opening: {
            signupAccount: inviter.account,
            signupKey: inviter.key,
            token: BOOT_TOKEN,
            fuel: units(OPENING_DEFAULTS.fuel),
            balance: units(OPENING_DEFAULTS.balance),
            pot: packages.includes("Mining") ? units(OPENING_DEFAULTS.pot) : 0n,
        },
    };
};

/**
 * AFTER THE BOOT, THE NODE'S OWN SETTING: sign-up is switched on, with no prompt, once the node sees the sign-up
 * account on the chain with its key (the boot made it). `development`: the operator chose the Development
 * template, and only then is the development sign-in (no identity check) switched on too; on any other chain that
 * switch is left as it was. Nothing is changed where the account is not there: Setup, Sign-up then says so.
 */
export const switchSignupOn = async (
    signup: {
        inviter: () => Promise<{ ready: boolean }>;
        config: () => Promise<{ open: boolean; dev_provider: boolean }>;
        save: (config: never) => Promise<void>;
    },
    development: boolean,
    wait: (ms: number) => Promise<void> = (ms) => new Promise((done) => setTimeout(done, ms)),
): Promise<"on" | "left"> => {
    // (The node's own view of the chain is a block behind for a moment.)
    for (let i = 0; !(await signup.inviter()).ready; i += 1) {
        if (i >= 20) return "left";
        await wait(500);
    }
    const config = await signup.config();
    if (!config.open || (development && !config.dev_provider)) await signup.save({ ...config, open: true, ...(development ? { dev_provider: true } : {}) } as never);
    return "on";
};
