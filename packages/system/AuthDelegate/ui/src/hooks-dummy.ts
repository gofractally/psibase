// THE DUMMY HOOKS: the contract of hooks.ts answered from memory. The mock
// (hooks-mock.ts) and the unit tests have these; no node, no plugin.
//
// The rule is a sample of the plugin's facts (the same as auth-delg's
// client plugin answers today); a test gives another to show the page
// follows what it is given.
import type { Created, NameRule, NewAccountHooks, Session } from "./hooks";

export const SAMPLE_RULE: NameRule = {
    min: 8,
    max: 10,
    allowed: "abcdefghijklmnopqrstuvwxyz0123456789-",
    firstLetter: false,
    lastHyphen: false,
    digit: false,
    reserved: ["x-", "-"],
    doubleHyphen: false,
};

export type DummyOptions = {
    user?: string;
    rule?: NameRule;
    /** Names that exist already. */
    taken?: string[];
    /** A refusal of the network's for every create; none: it is made. */
    sendFails?: () => string;
    /** False: the hooks have no `switchTo` (as a page that cannot ask the dock). */
    canSwitch?: boolean;
    /** Held until called: a test's (and the mock's) way to see the page while it waits. */
    gate?: () => Promise<void>;
};

export type Dummy = NewAccountHooks & {
    /** Everything asked of the hooks that changes something, in order. */
    calls: string[];
    /** Somebody else signs in (or, with "", nobody). */
    become(user: string): void;
};

export const makeDummy = (options: DummyOptions = {}): Dummy => {
    let session: Session = { ready: true, user: options.user ?? "alice" };
    const taken = new Set(options.taken ?? []);
    const heard = new Set<(session: Session) => void>();
    const calls: string[] = [];
    const become = (user: string) => {
        session = { ready: true, user };
        heard.forEach((handler) => handler(session));
    };
    return {
        calls,
        become,
        session: () => session,
        onSession: (handler) => {
            heard.add(handler);
            return () => void heard.delete(handler);
        },
        nameRule: async () => options.rule ?? SAMPLE_RULE,
        create: async (name): Promise<Created> => {
            calls.push(`create ${name}`);
            await options.gate?.();
            if (!session.user) throw new Error("Sign in to create an account.");
            const refused = options.sendFails?.();
            if (refused) throw new Error(refused);
            if (taken.has(name) || name === session.user) throw new Error(`The name ${name} is already taken. Choose another.`);
            taken.add(name);
            return { account: name };
        },
        ...(options.canSwitch === false
            ? {}
            : {
                  switchTo: async (account: string) => {
                      calls.push(`switch ${account}`);
                      // As the dock does it: the page is then the account's.
                      become(account);
                  },
              }),
        signIn: () => void calls.push("sign-in"),
    };
};
