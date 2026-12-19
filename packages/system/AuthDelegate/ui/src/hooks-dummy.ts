// THE DUMMY HOOKS: the contract of hooks.ts answered from memory. The mock
// (hooks-mock.ts) and the unit tests have these; no node, no plugin.
//
// It behaves as a plugin's live queries do: every open watch is handed an
// answer now and at each change; an account being made shows first as
// `pending` and then, when the network has it (`confirm`), as not; a
// refusal (`refuse`) takes it away again. Nothing here waits on a clock.
//
// The rule is a sample of the plugin's facts (the same as auth-delg's
// client plugin answers today); a test gives another to show the page
// follows what it is given.
import type { Live, NameRule, NewAccountHooks, Owned, Ownership, Session } from "./hooks";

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
    /** Names that exist already (and are somebody else's). */
    taken?: string[];
    /** The accounts the person owns already. */
    owned?: string[];
    /** A refusal of the network's for every create; none: it is made. */
    sendFails?: () => string;
    /** False: the hooks have no `switchTo` (as a page that cannot ask the dock). */
    canSwitch?: boolean;
    /** False: the hooks have no `watchOwned` (as a plugin with no such live query). */
    listsOwned?: boolean;
    /** False: the hooks have no `watchOwner`. */
    saysOwner?: boolean;
    /** Whether the owner's watch says changes arrive by themselves (auth-delg's plugin says they do not). */
    ownerFollowed?: boolean;
    /** True: what is sent stays pending until `confirm` or `refuse` (a test's way to see the page while it waits). */
    hold?: boolean;
};

export type Dummy = NewAccountHooks & {
    /** Everything asked of the hooks that changes something, in order. */
    calls: string[];
    /** Somebody else signs in (or, with "", nobody). */
    become(user: string): void;
    /** The network has what was sent: it is as shown, no longer pending. */
    confirm(): void;
    /** The network refused what was sent, with these words: it is gone again. */
    refuse(words: string): void;
    /** The rule changed: every watcher is answered again. */
    setRule(rule: NameRule): void;
    /** How many watches are open. */
    watching(): number;
};

export const makeDummy = (options: DummyOptions = {}): Dummy => {
    let session: Session = { ready: true, user: options.user ?? "alice" };
    let rule = options.rule ?? SAMPLE_RULE;
    const taken = new Set(options.taken ?? []);
    /** Whose each owned account is. */
    const owners = new Map<string, string>((options.owned ?? []).map((account) => [account, options.user ?? "alice"]));
    const unconfirmed: { name: string; owner: string; settle: (words?: string) => void }[] = [];
    const heard = new Set<(session: Session) => void>();
    const ruleWatchers = new Set<(item: Live<NameRule>) => void>();
    const ownedWatchers = new Set<(item: Live<Owned[]>) => void>();
    const ownerWatchers = new Set<(item: Live<Ownership | null>) => void>();
    const ownership = (): Live<Ownership | null> => {
        const owner = owners.get(session.user);
        return { pending: false, followed: options.ownerFollowed ?? false, data: owner ? { account: session.user, owner } : null };
    };
    const calls: string[] = [];

    const owned = (): Live<Owned[]> => ({
        pending: unconfirmed.some((one) => one.owner === session.user),
        followed: true,
        data: [
            ...[...owners].filter(([, owner]) => owner === session.user).map(([account]) => ({ account, pending: false })),
            ...unconfirmed.filter((one) => one.owner === session.user).map((one) => ({ account: one.name, pending: true })),
        ],
    });
    const tellOwned = () => {
        if (session.user) for (const watcher of [...ownedWatchers]) watcher(owned());
        if (session.user) for (const watcher of [...ownerWatchers]) watcher(ownership());
    };
    const tellRule = () => {
        if (session.user) for (const watcher of [...ruleWatchers]) watcher({ pending: false, followed: true, data: rule });
    };
    const become = (user: string) => {
        session = { ready: true, user };
        heard.forEach((handler) => handler(session));
        tellRule();
        tellOwned();
    };
    const settle = (words?: string) => {
        const one = unconfirmed.shift();
        if (!one) return;
        if (!words) owners.set(one.name, one.owner);
        tellOwned();
        one.settle(words);
    };
    return {
        calls,
        become,
        confirm: () => settle(),
        refuse: (words) => settle(words),
        setRule: (next) => {
            rule = next;
            tellRule();
        },
        watching: () => ruleWatchers.size + ownedWatchers.size + ownerWatchers.size,
        session: () => session,
        onSession: (handler) => {
            heard.add(handler);
            return () => void heard.delete(handler);
        },
        watchRule: (onItem) => {
            ruleWatchers.add(onItem);
            if (session.user) onItem({ pending: false, followed: true, data: rule });
            return () => void ruleWatchers.delete(onItem);
        },
        ...(options.listsOwned === false
            ? {}
            : {
                  watchOwned: (onItem: (item: Live<Owned[]>) => void) => {
                      ownedWatchers.add(onItem);
                      if (session.user) onItem(owned());
                      return () => void ownedWatchers.delete(onItem);
                  },
              }),
        ...(options.saysOwner === false
            ? {}
            : {
                  watchOwner: (onItem: (item: Live<Ownership | null>) => void) => {
                      ownerWatchers.add(onItem);
                      if (session.user) onItem(ownership());
                      return () => void ownerWatchers.delete(onItem);
                  },
              }),
        create: (name) =>
            new Promise<void>((resolve, reject) => {
                calls.push(`create ${name}`);
                if (!session.user) return reject(new Error("Sign in to create an account."));
                unconfirmed.push({ name, owner: session.user, settle: (words) => (words ? reject(new Error(words)) : resolve()) });
                tellOwned();
                if (options.hold) return;
                const refused = options.sendFails?.();
                // (As the plugin answers it on a node: the chain's refusal, with its kind before the words.)
                settle(refused ?? (taken.has(name) || owners.has(name) || name === session.user ? `chain: The name ${name} is already taken. Choose another.` : undefined));
            }),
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
