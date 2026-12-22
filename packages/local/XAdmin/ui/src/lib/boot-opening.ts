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
// THE AMOUNTS ARE THE OPERATOR'S, asked once on Create's summary with the defaults filled in (`signupChoices`): what
// is paid into the sign-up account and into the miner's pot goes into the boot's own last step; the gift to each new
// person is the node's own setting, saved before the boot is built (src/lib/boot-chain.ts).
//
// Nothing here reads `window` (test/boot-opening.test.mjs).
import { type Covers, INVITE_TERMS, invitationsCovered } from "./signup-count.ts";
import { amountUnits } from "./signup-amounts.ts";

/** The network's token in a boot of this tree's packages, and its decimal places (Genesis: psi, 4). */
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

/** The same, as Create's fields start: the gift to each new person (the sign-up service's own first setting), and the two payments. */
export const CHOICE_DEFAULTS = { gift: "100", fund: "100000", pot: "1000000" } as const;
export interface ChoiceFields {
    gift: string;
    fund: string;
    pot: string;
}
/**
 * WHAT THE PRODUCER'S ACCOUNT STARTS WITH, in whole tokens (Genesis, `TREASURY`): the boot pays the sign-up account,
 * its fuel and the miner's pot out of it, and a payment of more than it holds would stop the boot in its last step.
 * `OPENING_MOST`: the most the two payments may come to together; the rest stays for the sign-up account's fuel and
 * what the boot itself costs the producer.
 */
export const PRODUCER_STARTS_WITH = 500_000_000n;
export const OPENING_MOST = 498_000_000n;
/** The most an invitation can give that the page allows, in whole tokens; under Invite's `favorMax` (9e15 at 4 decimal places). */
export const GIFT_MOST = 90_000_000n;

export interface Choices {
    /** The gift, as the node's setting has it: a decimal. */
    gift: string;
    /** In the token's smallest units. */
    balance: bigint;
    pot: bigint;
    /** How many new people the sign-up account's first payment is enough for, by the service's own rule. */
    covers: Covers;
}

const grouped = (whole: bigint): string => whole.toString().replace(/\B(?=(\d{3})+$)/g, ",");
const NAMES = { gift: "Gift to each new person", fund: "Paid into the sign-up account", pot: "Paid into the miner's pot" } as const;

/**
 * THE SIGN-UP CHOICES AS TYPED, checked before anything is sent: each an amount of the token (4 decimal places at
 * most), and the two payments together not more than the producer's account can pay. `pot` is not read where the
 * boot pays no pot (`withPot` false). A refusal is in words for the operator, and names the limit.
 */
export const signupChoices = (fields: ChoiceFields, withPot: boolean): { choices?: Choices; refusal?: string } => {
    const units = {} as Record<keyof ChoiceFields, bigint>;
    for (const field of ["gift", "fund", "pot"] as const) {
        if (field === "pot" && !withPot) {
            units.pot = 0n;
            continue;
        }
        const text = fields[field].trim();
        if (!/^\d+(\.\d+)?$/.test(text)) return { refusal: `${NAMES[field]}: ${text ? `"${text}" is not an amount` : "an amount is needed"}. Use digits only, such as 100 or 2.5.` };
        if ((text.split(".")[1] ?? "").length > BOOT_TOKEN_PRECISION) return { refusal: `${NAMES[field]}: "${text}" has more than ${BOOT_TOKEN_PRECISION} decimal places, which is all the network's token has.` };
        try {
            units[field] = amountUnits(text, BOOT_TOKEN_PRECISION);
        } catch {
            return { refusal: `${NAMES[field]}: "${text}" is more than the network's token can hold.` };
        }
    }
    const one = 10n ** BigInt(BOOT_TOKEN_PRECISION);
    if (units.gift > GIFT_MOST * one) return { refusal: `${NAMES.gift}: a gift can be ${grouped(GIFT_MOST)} psi at most.` };
    if (units.fund + units.pot > OPENING_MOST * one)
        return {
            refusal: `${withPot ? "The sign-up account and the miner's pot together" : "The sign-up account"} can be paid ${grouped(OPENING_MOST)} psi at most: your account starts with ${grouped(PRODUCER_STARTS_WITH)} psi and pays ${withPot ? "both" : "it"}.`,
        };
    // (The gift as the node keeps it: the amount typed, without zeros that say nothing.)
    const gift = fields.gift.trim().replace(/^0+(?=\d)/, "").replace(/(\.\d*?)0+$/, "$1").replace(/\.$/, "");
    return {
        choices: {
            gift,
            balance: units.fund,
            pot: units.pot,
            covers: invitationsCovered({ held: units.fund, fuel: OPENING_DEFAULTS.fuel * one, gift: units.gift, terms: INVITE_TERMS }),
        },
    };
};

/** The line under Create's fields: how many new people the first payment is enough for; and, where it is so, what limits it. */
export const coversWords = (covers: Covers): { line: string; limit?: string } => ({
    line: covers.count === 0n ? "Enough for 0 new people." : `Enough for about ${grouped(covers.count)} new ${covers.count === 1n ? "person" : "people"}.`,
    ...(covers.limitedByFuel ? { limit: "Limited by the sign-up account's fuel." } : {}),
});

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
export const openingFor = (
    packages: readonly string[],
    inviter: { account: string; key: string } | undefined,
    amounts: { balance: bigint; pot: bigint } = { balance: units(OPENING_DEFAULTS.balance), pot: units(OPENING_DEFAULTS.pot) },
): { opening?: Opening; why?: string } => {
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
            balance: amounts.balance,
            pot: packages.includes("Mining") ? amounts.pot : 0n,
        },
    };
};

/**
 * BEFORE THE BOOT, THE NODE'S OWN SETTING: the sign-up account's name made one the boot can make, and the gift the
 * one chosen on Create's summary (`gift`; left out, the gift is left as the node has it). Nothing where the setting
 * already is so.
 */
export const settingForBoot = <C extends { inviter: string; gift: string }>(config: C, gift: string | undefined): C | undefined => {
    const inviter = canBeMade(config.inviter) ? config.inviter : SIGNUP_ACCOUNT;
    const wanted = gift ?? config.gift;
    return inviter === config.inviter && wanted === config.gift ? undefined : { ...config, inviter, gift: wanted };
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
