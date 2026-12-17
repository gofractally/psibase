// THE ONE HOOKS MODULE OF "NEW ACCOUNT". Everything the page (new-account.ts) needs of the network it asks HERE: the
// rule a name follows, whether a name is taken, and the making itself. As with roles (roles-hooks.ts) there is no
// switch between a real and a made-up network: `newAccount` asks the network, and `dummyNewAccount` is a made-up
// one FOR THE UNIT TESTS ONLY; nothing of it is in the dock's pages.
//
// WHERE THE NETWORK CANNOT BE ASKED, THAT IS WHAT IS ANSWERED ("unavailable"): never a made-up success.
import { type Created, type NameRule, ruleOf } from "./new-account-core";

export interface NewAccountHooks {
    /** The facts of the rule a new name follows. Undefined: the network cannot say (nothing can be made here). */
    nameRule(): Promise<NameRule | undefined>;
    /** Whether an account of that name exists. Undefined: it could not be asked (nothing is said; the making answers). */
    exists(name: string): Promise<boolean | undefined>;
    /** ONE TRANSACTION, the person's: an account of that name, owned by the person in use (the service says who that is; the page names no owner). */
    create(name: string): Promise<Created>;
}

/**
 * The service whose client plugin makes an account owned by the person in use (`new_account(name)`) and says the
 * rule a name follows (`name_rule()`): BY ITS ACCOUNT (`auth-delg`, AuthDelegate.hpp `service`), which is what the
 * dock asks an app by. Its package is named `auth-delegate`: that is no account (an account's name is 10 characters
 * at the most), and the supervisor's frame refuses a channel that names it, whole.
 */
export const OWNED_APP = "auth-delg";
const METHOD = "new_account";
const RULE = "name_rule";

/** What the dock's asking says when it did not ask at all (carry.ts `ask`; main.ts before the supervisor's frame is there). */
const NOT_ASKED: ReadonlySet<string> = new Set(["not asked", "no supervisor yet"]);
/** What it says when it asked and nothing came back in time. */
const NO_ANSWER = "no answer";

type Ask = (app: string, method: string, args: object) => Promise<unknown>;
let plugin: Ask = () => Promise.reject(new Error("no supervisor yet"));
let person: () => string | null | undefined = () => undefined;
let existsAsked: (name: string) => Promise<boolean> = () => Promise.reject(new Error("no supervisor yet"));
/**
 * Given by main.ts: the dock's way of asking an app's client plugin (carry.ts `ask`), who the dock is open as, and
 * the question "is there an account of this name" (the accounts service's, as roles-hooks.ts asks it; it rejects
 * where it could not be asked).
 */
export const connectNewAccount = (ask: Ask, who: typeof person, exists: typeof existsAsked): void => {
    plugin = ask;
    person = who;
    existsAsked = exists;
};

export const newAccount: NewAccountHooks = {
    // THE RULE IS THE SERVICE'S ANSWER AND NOTHING ELSE: where it cannot be asked, or what it answers is no rule,
    // there is none (the page says nothing can be made here). The page has no rule of its own to fall back on.
    nameRule: () => plugin(OWNED_APP, RULE, {}).then(ruleOf, () => undefined),
    exists: (name) => existsAsked(name).then(
        (is) => is,
        () => undefined,
    ),
    create: async (name) => {
        // (Nobody signed in: nothing is asked. The owner is not an argument: the service takes the person in use.)
        if (!person()) return { ok: false, why: "unavailable" };
        try {
            await plugin(OWNED_APP, METHOD, { name });
            return { ok: true };
        } catch (thrown) {
            const raw = thrown instanceof Error ? thrown.message : String(thrown);
            if (NOT_ASKED.has(raw)) return { ok: false, why: "unavailable" };
            if (raw === NO_ANSWER) return { ok: false, why: "silent" };
            return { ok: false, why: "refused", raw };
        }
    },
};

// ---------------------------------------------------------------------
// A MADE-UP NETWORK, for the unit tests.

/** The made-up network's own rule (the unit tests'; nothing of the dock's pages reads it). */
export const DUMMY_RULE: NameRule = { min: 8, max: 10, allowed: "abcdefghijklmnopqrstuvwxyz0123456789-", firstLetter: true, lastHyphen: false, digit: false, reserved: ["x-"], doubleHyphen: true };

export interface Dummy {
    rule?: NameRule;
    /** Names that exist already. */
    taken?: readonly string[];
    /** `exists` cannot be asked. */
    deaf?: boolean;
    /** What a press of "Create account" is answered, instead of making it. */
    fail?: Exclude<Created, { ok: true }>;
    /** The network cannot say a rule. */
    notBuilt?: boolean;
}
export const dummyNewAccount = (story: Dummy = {}): NewAccountHooks & { made: string[]; pressed: string[] } => {
    const made: string[] = [];
    /** Every making asked for, made or not. */
    const pressed: string[] = [];
    const taken = () => [...(story.taken ?? ["alice-2026", "treasury1"]), ...made];
    return {
        made,
        pressed,
        nameRule: () => Promise.resolve(story.notBuilt ? undefined : (story.rule ?? DUMMY_RULE)),
        exists: (name) => Promise.resolve(story.deaf ? undefined : taken().includes(name)),
        create: (name) => {
            pressed.push(name);
            if (story.notBuilt) return Promise.resolve({ ok: false, why: "unavailable" });
            if (story.fail) return Promise.resolve(story.fail);
            if (taken().includes(name)) return Promise.resolve({ ok: false, why: "refused", raw: "account already exists" });
            made.push(name);
            return Promise.resolve({ ok: true });
        },
    };
};
