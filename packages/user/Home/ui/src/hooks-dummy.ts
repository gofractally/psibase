// THE DUMMY HOOKS (hooks.ts): sample data in memory, for a mock of the dock and for the unit tests of a view.
//
// Every value has an answer here, and each can be put in each state a view must draw (`put`): answered, answered
// with something not yet confirmed, answered and not followed, not answered yet, and failed with a reason. What the
// person does changes the sample (an app added is among the account's apps) and whoever watches is handed it again,
// as a plugin's answer would change. Nothing is asked of anybody, and nothing runs on a clock.
import type { ChangedKey, Fuel, HomeHooks, Money, Receipt, Watch } from "./hooks";
import type { Role } from "./roles-hooks";
import type { StoreCard } from "./store";

/** Everything watched, by its name in `HomeHooks`. */
export type Watched = "fuel" | "money" | "changedKeys" | "rolesOf" | "myApps" | "apps" | "featured" | "app" | "settingsFile" | "isContact" | "provider";
/** What is read once. */
export type ReadOnce = "categories" | "claimants" | "myHosts" | "madeMe";
/** What the person does. */
export type Done = "addApp" | "removeApp" | "adoptKey" | "dismissKey" | "writeSettings";
/**
 * THE STATE A VALUE IS SHOWN IN. "answered": its answer, followed. "pending": its answer, with something the network
 * has not confirmed yet. "not-followed": its answer, as of when it was read. "waiting": nothing has come yet.
 * `{ error }`: it could not be read, for that reason.
 */
export type Shown = "answered" | "pending" | "not-followed" | "waiting" | { error: string };

const card = (account: string, name: string, line: string, category: string): StoreCard => ({ account, name, line, category, icon: "", preAdded: false });
const role = (account: string, level: Role["level"], more: Partial<Role> = {}): Role => ({ account, authService: "auth-multi", level, public: false, owned: false, deeper: false, waiting: 0, ready: 0, ...more });

/** The sample: one person's dock on a small network. */
const sample = () => ({
    account: "alice1",
    fuel: { enabled: true, token: 1, balance: "7200000", capacity: "10000000" } as Fuel,
    /** The balance of each token the account holds, by the token's number. */
    money: { 1: { amount: "40.0000", label: "psi" } } as Record<number, Money>,
    /** Every app the store lists. */
    listing: [
        card("tokens", "Wallet", "Your tokens: send, receive, and what is waiting for you.", "money"),
        card("chat", "Chat", "Private messages and small groups, sealed end to end.", "social"),
        card("ipfs", "Files", "Keep files and folders on the network, and share them by a link.", "productivity"),
        card("contacts", "Contacts", "Accounts you gave a name of your own, kept on this device.", "social"),
        card("profiles", "Profile", "Your name and picture, as other accounts see them.", "social"),
        card("vserver", "Resources", "Your fuel, and what the network charges for it.", "network"),
        card("forum", "Forum", "Communities: topics, replies, likes, and the people who keep them.", "social"),
        card("exchange", "Exchange", "Trade tokens with other accounts, at prices you set.", "money"),
        card("mail", "Mail", "Letters to people on this network, sealed so that only the two of you can read them.", "social"),
        card("mining", "Mining", "Mine in this browser and be paid in the network's token.", "money"),
    ],
    /** The accounts of the apps in the person's dock, in its order; and of the featured ones. */
    mine: ["tokens", "chat", "ipfs", "contacts", "profiles", "vserver"],
    featured: ["forum", "exchange"],
    categories: ["money", "social", "productivity", "network"],
    changedKeys: { keys: [{ account: "bob22", app: "chat", was: "3f9a 11c0 7e52 a8d4", now: "b071 5c2e 9d10 44fa", answer: true }] as ChangedKey[], more: false, full: [] as string[] },
    settingsFile: null as Uint8Array | null,
    /** The accounts each account may act as. */
    roles: { alice1: [role("bakery5", "approve", { waiting: 2 }), role("choir7", "propose"), role("street-news3", "view", { public: true })] } as Record<string, Role[]>,
    contacts: ["bob22", "carol3"],
    /** Where an account is reached, if not here. */
    providers: { dave4: "https://other.example" } as Record<string, string>,
    /** Who registered each host's domain, and the hosts the person lists as their own. */
    claimants: { "files.example": ["files4"] } as Record<string, string[]>,
    myHosts: ["files4"],
    /** The invitation that made the account. */
    invite: 7,
});
export type Sample = ReturnType<typeof sample>;

export const hooksDummy = () => {
    let data = sample();
    const shown = new Map<Watched | ReadOnce, Shown>();
    /** Each open watch's way to be handed its value as it is now, by the value's name. */
    const open = new Map<Watched, Set<() => void>>();
    const members = new Map<string, Set<(block?: number) => void>>();
    const answers = new Map<Done, Receipt>();
    const done: { did: Done; with: unknown }[] = [];
    const retried: Watched[] = [];

    /** Whoever watches `value` is handed it as it is now. */
    const said = (value: Watched) => {
        for (const hand of [...(open.get(value) ?? [])]) hand();
    };
    const watch =
        <T>(value: Watched, answer: () => T): Watch<T> =>
        (onItem) => {
            const hand = () => {
                const state = shown.get(value) ?? "answered";
                if (state === "waiting") return;
                if (typeof state === "object") return onItem({ pending: false, followed: false, error: { reason: state.error, retry: () => (retried.push(value), hand()) } });
                onItem({ pending: state === "pending", followed: state !== "not-followed", data: answer() });
            };
            let of = open.get(value);
            if (!of) open.set(value, (of = new Set()));
            of.add(hand);
            hand();
            return () => void of.delete(hand);
        };
    const once = <T>(value: ReadOnce, answer: () => T): Promise<T> => {
        const state = shown.get(value) ?? "answered";
        if (state === "waiting") return new Promise<T>(() => undefined);
        return typeof state === "object" ? Promise.reject(new Error(state.error)) : Promise.resolve(answer());
    };
    const cards = (accounts: readonly string[]) => accounts.flatMap((account) => data.listing.find((c) => c.account === account) ?? []);
    /** What the person did: kept in `done`; applied to the sample unless another answer was set for it (`answer`). */
    const did = (what: Done, args: unknown, apply: () => void): Promise<Receipt> => {
        done.push({ did: what, with: args });
        const receipt = answers.get(what) ?? { state: "applied" };
        if (receipt.state === "applied") apply();
        return Promise.resolve({ ...receipt });
    };
    const settle = (what: "adoptKey" | "dismissKey", key: Pick<ChangedKey, "account" | "app" | "now">) =>
        did(what, key, () => {
            data.changedKeys.keys = data.changedKeys.keys.filter((k) => !(k.account === key.account && k.app === key.app && k.now === key.now));
            said("changedKeys");
        });

    const hooks: HomeHooks = {
        connect: () => undefined,
        began(account) {
            if (account !== null) data.account = account;
            for (const value of [...open.keys()]) said(value);
        },
        fuel: watch("fuel", () => ({ ...data.fuel })),
        money: (token) => watch("money", () => (data.money[token] ? { ...data.money[token] } : null)),
        changedKeys: watch("changedKeys", () => ({ keys: data.changedKeys.keys.map((k) => ({ ...k })), more: data.changedKeys.more, full: [...data.changedKeys.full] })),
        rolesOf: (who) => watch("rolesOf", () => (data.roles[who] ?? []).map((r) => ({ ...r }))),
        members: (service) => (onItem) => {
            let of = members.get(service);
            if (!of) members.set(service, (of = new Set()));
            const tell = (block?: number) => onItem({ pending: false, followed: true, data: block === undefined ? {} : { block } });
            of.add(tell);
            return () => void of.delete(tell);
        },
        myApps: watch("myApps", () => cards(data.mine)),
        apps: (category, search) =>
            watch("apps", () => {
                const fit = data.listing.filter((c) => (!category || c.category === category) && c.name.toLowerCase().startsWith(search.toLowerCase()));
                return { cards: fit.slice(0, 24), more: fit.length > 24 };
            }),
        featured: watch("featured", () => cards(data.featured)),
        app: (account) => watch("app", () => data.listing.find((c) => c.account === account) ?? null),
        categories: () => once("categories", () => [...data.categories]),
        settingsFile: watch("settingsFile", () => data.settingsFile),
        isContact: (account) => watch("isContact", () => data.contacts.includes(account)),
        provider: (account) => watch("provider", () => data.providers[account] ?? ""),
        claimants: (domain) => once("claimants", () => [...(data.claimants[domain] ?? [])]),
        myHosts: () => once("myHosts", () => [...data.myHosts]),
        madeMe: (invite) => once("madeMe", () => invite === data.invite),
        addApp: (account) =>
            did("addApp", account, () => {
                if (!data.mine.includes(account) && data.listing.some((c) => c.account === account)) data.mine.push(account);
                said("myApps");
            }),
        removeApp: (account) =>
            did("removeApp", account, () => {
                data.mine = data.mine.filter((one) => one !== account);
                said("myApps");
            }),
        adoptKey: (key) => settle("adoptKey", key),
        dismissKey: (key) => settle("dismissKey", key),
        writeSettings: (bytes) =>
            did("writeSettings", bytes, () => {
                data.settingsFile = bytes;
                said("settingsFile");
            }),
    };

    return {
        hooks,
        /** The sample as it is now: change it, then `said(value)` hands it to whoever watches. */
        get data() {
            return data;
        },
        said,
        /** Puts a value in a state: whoever watches it is handed it so now, and whoever opens it later is too. */
        put(value: Watched | ReadOnce, state: Shown) {
            shown.set(value, state);
            if (open.has(value as Watched)) said(value as Watched);
        },
        /** The plugin of the auth service `service` tells of a change of members (of `block`, where it says one). */
        membersChanged(service: string, block?: number) {
            for (const tell of [...(members.get(service) ?? [])]) tell(block);
        },
        /** What the person's next press of `did` is answered (not applied: nothing changes). */
        answer(did: Done, receipt: Receipt) {
            answers.set(did, receipt);
        },
        /** What the person did, in order; and each "Try again" pressed on a value that failed. */
        done,
        retried,
        /** As at the start: the sample, every value answered, nothing done. Whoever watches is handed it. */
        reset() {
            data = sample();
            shown.clear();
            answers.clear();
            done.length = 0;
            retried.length = 0;
            for (const value of [...open.keys()]) said(value);
        },
    };
};

/** The one dummy of a build: its hooks (`#hooks`), and the hand that puts them in a state. */
export const dummy = hooksDummy();
export const hooks: HomeHooks = dummy.hooks;
