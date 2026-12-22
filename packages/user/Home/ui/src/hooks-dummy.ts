// THE DUMMY HOOKS (hooks.ts): sample data in memory, for a mock of the dock and for the unit tests of a view.
//
// Every value has an answer here, and each can be put in each state a view must draw (`put`): answered, answered
// with something not yet confirmed, answered and not followed, not answered yet, and failed with a reason. What the
// person does changes the sample (an app added is among the account's apps) and whoever watches is handed it again,
// as a plugin's answer would change. Nothing is asked of anybody, and nothing runs on a clock.
//
// ACTING IN THE BACKGROUND (hooks.ts `BackgroundHooks`) is answered as the supervisor answers Home: its record of the
// apps that asked, its question when an app asks (`backgroundAsk`, here the test's or the mock's hand), and its own
// refusals. (The live hooks ask the supervisor's frame itself: hooks-live.ts.)
//
// THE RECORD OF WHAT THIS BROWSER SENT (hooks.ts `SignedHooks`) is answered the same way: the supervisor's lines of
// which apps may read it, its question when an app's page reads with no line (`signedAsk`, the test's or the mock's
// hand), its refusals, its notice of a transaction this browser did not send (`signedSeen`), its rows of those the
// person was not told of (`signedFound`: one found while Home was closed), and what its frame's hello names (`names`).
//
// HOW MUCH OF THAT RECORD THIS DEVICE KEEPS (hooks.ts `SignedKeepHooks`), the same way: the supervisor's two settings
// for the account, its question when an app's page asks for settings that lower a limit (`signedKeepAsk`, the test's
// or the mock's hand), what it finds when it works the figures out again at a yes (`then`: more would go than was
// shown, and it asks once more), and its refusals.
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import type { BackgroundActed, BackgroundAsked, BackgroundOver, BackgroundRow, BackgroundWhy, ChangedKey, Fuel, HomeHooks, Money, Receipt, SignedAsked, SignedElsewhere, SignedKeep, SignedKeepAsked, SignedKeepHooks, SignedKeepOver, SignedLine, SignedMissed, SignedOver, SignedRemoves, SignedRow, SignedWhy, Watch } from "./hooks";
import type { Role } from "./roles-hooks";
import { elsewhereOf, signedKeepAskedOf } from "./signed-wire";
import type { StoreCard } from "./store";

/** Everything watched, by its name in `HomeHooks`. */
export type Watched = "fuel" | "money" | "changedKeys" | "rolesOf" | "myApps" | "apps" | "featured" | "app" | "settingsFile" | "isContact" | "provider" | "backgroundList" | "signedList";
/** What is read once. */
export type ReadOnce = "categories" | "claimants" | "myHosts" | "madeMe";
/** What the person does. */
export type Done = "addApp" | "removeApp" | "adoptKey" | "dismissKey" | "writeSettings" | "backgroundAnswer" | "backgroundSet" | "signedAnswer" | "signedSet" | "signedMissed" | "signedTold" | "signedKeepAnswer";
/** What is answered by the supervisor's own word (hooks.ts `BackgroundSaid`, `SignedSaid`, `SignedMissed`). */
export type Turned = "backgroundAnswer" | "backgroundSet" | "signedAnswer" | "signedSet" | "signedMissed" | "signedTold" | "signedKeepAnswer";
/** The supervisor's own word for a refusal of each. */
type WhyOf<What extends Turned> = What extends "signedAnswer" | "signedSet" | "signedMissed" | "signedTold" | "signedKeepAnswer" ? SignedWhy : BackgroundWhy;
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
    /** The apps that asked to act in the background, each with its switch: the supervisor's record for the account. Nobody has asked. */
    background: [] as BackgroundRow[],
    /** The apps that have a line on who may read the record of what this browser sent: the supervisor's record for the account. Nobody has asked. */
    signed: [] as SignedLine[],
    /** The supervisor's rows of the transactions applied as an account that this browser did not send, each with whether Home said the person was shown it. None. */
    elsewhere: [] as (SignedRow & { account: string; told: boolean })[],
    /** For how many days this device keeps the record of what was sent, and in how much space: the supervisor's two settings for the account. No limit. */
    keep: { keepDays: 0, quota: 0 } as SignedKeep,
});
/** The supervisor's own limit: "Allow" pressed on a question that was up for less is refused (`too-soon`). */
const SHOWN_AT_LEAST_MS = 1200;
const ANSWERS: readonly unknown[] = ["allow", "not-now", "undecided"];
/** An app's name, by the tree's shared rule for one (packages/shared-ui/lib/account-form.ts). */
const APP_NAME = appNamePattern;
/** The supervisor's own: what its frame's hello names of the record, the most rows it lists as missed, the most ids it takes as told, and an id as it takes one. */
const NAMES = ["signed", "signed-elsewhere"];
const MOST_MISSED = 50;
const MOST_TOLD = 64;
const TOLD_ID = /^[0-9a-f]{64}$/;
/** The supervisor's own: after a line that says no, how long before an app's page that says the person pressed has them asked again. */
const ASK_AGAIN_MS = 60_000;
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
    /** The questions that are up at the supervisor (one for an app), whoever listens for them, and what it refuses whatever is asked. */
    let asks: BackgroundAsked[] = [];
    let lastAsk = 0;
    const SESSION = 1;
    const heard = new Set<(event: BackgroundAsked | BackgroundOver) => void>();
    const refusals = new Map<Turned, BackgroundWhy | SignedWhy>();
    /** What the supervisor's frame goes without a word on (`lose`): the page is being left, and the frame with it. */
    const lost = new Set<Turned>();
    const tell = (event: BackgroundAsked | BackgroundOver) => {
        for (const hear of [...heard]) hear({ ...event });
    };
    /** The questions "may this app read the record?" that are up at the supervisor (one for an app), and whoever listens for them and for its notices. */
    let signedAsks: SignedAsked[] = [];
    let lastSignedAsk = 0;
    const signedHeard = new Set<(event: SignedAsked | SignedOver) => void>();
    const elsewhere = new Set<(event: SignedElsewhere) => void>();
    /** What the supervisor's frame says it answers of the record (its hello's `answers`). */
    let named: readonly string[] = NAMES;
    /** The row of a transaction applied as `account` that this browser did not send: written once for an id, as the supervisor writes it (its name: the start of the id). */
    const found = (id: string, how: { account?: string; block?: number; at?: number; name?: string }) => {
        const account = how.account ?? data.account;
        let row = data.elsewhere.find((one) => one.account === account && one.id === id);
        if (!row) data.elsewhere.push((row = { id, block: how.block ?? 1, at: how.at ?? Date.now(), name: how.name ?? id.slice(0, 24), account, told: false }));
        return row;
    };
    const tellSigned = (event: SignedAsked | SignedOver) => {
        for (const hear of [...signedHeard]) hear({ ...event });
    };
    /** The app's line is written, as the supervisor writes it: whoever watches the list is handed it, and a question that was up for that app is over. */
    const writeLine = (app: string, allowed: boolean) => {
        data.signed = [...data.signed.filter((line) => line.app !== app), { app, allowed, at: Date.now() }];
        said("signedList");
        const up = signedAsks.filter((one) => one.app === app);
        signedAsks = signedAsks.filter((one) => one.app !== app);
        for (const one of up) tellSigned({ kind: "dock-signed-over", session: one.session, ask: one.ask });
    };
    /** The questions "keep less history on this device?" that are up at the supervisor (one for an app), counted apart from the others, and whoever listens for them. */
    let keepAsks: SignedKeepAsked[] = [];
    let lastKeepAsk = 0;
    const keepHeard = new Set<(event: SignedKeepAsked | SignedKeepOver) => void>();
    const tellKeep = (event: SignedKeepAsked | SignedKeepOver) => {
        for (const hear of [...keepHeard]) hear({ ...event });
    };
    /** By app: what the supervisor finds would go when it works the figures out again at a yes, where that is more than its question showed. */
    const keepThen = new Map<string, SignedRemoves>();
    /** A few turns of the queue later: once whoever was answered has had the answer. (No clock is read or waited on.) */
    const afterAnswer = (run: () => void, turns = 8) => queueMicrotask(() => (turns > 0 ? afterAnswer(run, turns - 1) : run()));
    /**
     * The question is put, as the supervisor puts it: its number is the next, and whoever listens is told. TOLD AS HOME'S
     * READER READS THE FRAME'S MESSAGE (signed-wire.ts `signedKeepAskedOf`, the one reader there is): one that is not in
     * its shape is told to nobody, as the dock's door drops it. `again`: Home's own mark, put where the dock's door puts it.
     */
    const putKeep = (app: string, was: SignedKeep, asked: SignedKeep, removes: SignedRemoves, again: boolean): number | undefined => {
        const read = signedKeepAskedOf({ kind: "dock-signed-keep", session: SESSION, ask: lastKeepAsk + 1, app, account: data.account, was, asked, removes });
        if (!read) return undefined;
        lastKeepAsk = read.ask;
        const put: SignedKeepAsked = again ? { ...read, again: true } : read;
        keepAsks = [...keepAsks, put];
        tellKeep(put);
        return put.ask;
    };
    /** Whoever is told of each transaction an app submits in the background. */
    const acts = new Set<(event: BackgroundActed) => void>();
    /** What the supervisor says of an answer or a switch: its refusal where one was set (`refuse`), else what `turn` says having done it. */
    const turned = <What extends Turned>(what: What, args: unknown, turn: () => WhyOf<What> | undefined): Promise<{ ok: true } | { ok: false; why: WhyOf<What> }> => {
        done.push({ did: what, with: args });
        // (THE FRAME IS GONE BEFORE ITS WORD: what was asked of it was heard, nothing is done, and no word ever comes.)
        if (lost.has(what)) return new Promise(() => undefined);
        const why = (refusals.get(what) as WhyOf<What> | undefined) ?? turn();
        return Promise.resolve(why ? { ok: false, why } : { ok: true });
    };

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

    const hooks: HomeHooks & SignedKeepHooks = {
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

        // ---- acting in the background, as the supervisor keeps it (Supervisor BACKGROUND-SEND.md, "For Home") ----
        backgroundAsks: (onEvent) => {
            heard.add(onEvent);
            return () => void heard.delete(onEvent);
        },
        backgroundActs: (onEvent) => {
            acts.add(onEvent);
            return () => void acts.delete(onEvent);
        },
        backgroundAnswer: (of, answer, shown_ms) =>
            turned("backgroundAnswer", { session: of.session, ask: of.ask, answer, shown_ms }, () => {
                if (!Number.isSafeInteger(of.ask) || !ANSWERS.includes(answer) || typeof shown_ms !== "number" || Number.isNaN(shown_ms)) return "not-an-answer";
                if (answer === "allow" && shown_ms < SHOWN_AT_LEAST_MS) return "too-soon";
                // (An answer to a question that is over changes nothing, and is not refused.)
                const up = asks.find((one) => one.session === of.session && one.ask === of.ask);
                if (!up) return undefined;
                asks = asks.filter((one) => one !== up);
                // ("Allow" is kept as on and "Not now" as off, with the app's reason; closed with nothing pressed, nothing is kept.)
                if (answer === "undecided") return undefined;
                data.background = [...data.background.filter((row) => row.app !== up.app), { app: up.app, on: answer === "allow", reason: up.reason, at: Date.now() }];
                said("backgroundList");
                return undefined;
            }),
        // (The apps that asked, by name.)
        backgroundList: watch("backgroundList", () => data.background.map((row) => ({ ...row })).sort((a, b) => (a.app < b.app ? -1 : a.app > b.app ? 1 : 0))),
        backgroundSet: (app, on) =>
            turned("backgroundSet", { app, on }, () => {
                if (typeof app !== "string" || !APP_NAME.test(app) || typeof on !== "boolean") return "not-an-app";
                // (The switch of an app that asked, and of no other.)
                if (!data.background.some((row) => row.app === app)) return "not-asked";
                data.background = data.background.map((row) => (row.app === app ? { ...row, on, at: Date.now() } : row));
                said("backgroundList");
                return undefined;
            }),

        // ---- the record of what this browser sent, as the supervisor keeps who may read it (Supervisor SIGNED-LOG.md, "For Home") ----
        signedAsks: (onEvent) => {
            signedHeard.add(onEvent);
            return () => void signedHeard.delete(onEvent);
        },
        signedElsewhere: (onEvent) => {
            elsewhere.add(onEvent);
            return () => void elsewhere.delete(onEvent);
        },
        signedAnswer: (of, answer, shown_ms) =>
            turned("signedAnswer", { session: of.session, ask: of.ask, answer, shown_ms }, () => {
                // (A question that is not up, over or never asked, has no page's channel to be answered on.)
                const up = signedAsks.find((one) => one.session === of.session && one.ask === of.ask);
                if (!up) return "not-a-page";
                if ((answer !== "allow" && answer !== "deny") || typeof shown_ms !== "number" || Number.isNaN(shown_ms)) return "not-a-line";
                if (answer === "allow" && shown_ms < SHOWN_AT_LEAST_MS) return "too-soon";
                // ("Allow" is a line that gives leave; "Not now", and closed with nothing pressed, one that does not. The question is over with its line.)
                writeLine(up.app, answer === "allow");
                return undefined;
            }),
        // (The apps that have a line, by name. A supervisor whose frame names no `signed` keeps no lines: no app.)
        signedList: watch("signedList", () => (named.includes("signed") ? data.signed.map((line) => ({ ...line })).sort((a, b) => (a.app < b.app ? -1 : a.app > b.app ? 1 : 0)) : [])),
        signedSet: (app, allowed, shown_ms) =>
            turned("signedSet", { app, allowed, shown_ms }, () => {
                if (!named.includes("signed")) return "not-asked";
                if (typeof app !== "string" || !APP_NAME.test(app) || typeof allowed !== "boolean" || typeof shown_ms !== "number" || Number.isNaN(shown_ms)) return "not-a-line";
                // (The switch of an app that asked, and of no other.)
                if (!data.signed.some((line) => line.app === app)) return "not-asked";
                if (allowed && shown_ms < SHOWN_AT_LEAST_MS) return "too-soon";
                writeLine(app, allowed);
                return undefined;
            }),
        // (The rows of who is signed in that Home has not said the person was shown: the newest first, 50 at the most.)
        signedMissed: () => {
            done.push({ did: "signedMissed", with: { account: data.account } });
            if (!named.includes("signed-elsewhere")) return Promise.resolve<SignedMissed>({ ok: true, missed: [], more: false });
            const why = refusals.get("signedMissed") as SignedWhy | undefined;
            if (why) return Promise.resolve<SignedMissed>({ ok: false, why });
            const untold = data.elsewhere.filter((row) => row.account === data.account && !row.told).sort((a, b) => b.at - a.at);
            return Promise.resolve<SignedMissed>({ ok: true, missed: untold.slice(0, MOST_MISSED).map(({ id, block, at, name }) => ({ id, block, at, name })), more: untold.length > MOST_MISSED });
        },
        signedTold: (ids) =>
            turned("signedTold", { ids: [...ids] }, () => {
                if (!named.includes("signed-elsewhere")) return "no-answer";
                if (!Array.isArray(ids) || ids.length > MOST_TOLD || !ids.every((id) => typeof id === "string" && TOLD_ID.test(id))) return "not-a-line";
                // (Each row of who is signed in that has one of the ids is marked; an id with no such row changes nothing.)
                for (const row of data.elsewhere) if (row.account === data.account && ids.includes(row.id)) row.told = true;
                return undefined;
            }),

        // ---- how much of that record this device keeps: the question before a limit is lowered (Supervisor SIGNED-LOG.md) ----
        signedKeepAsks: (onEvent) => {
            keepHeard.add(onEvent);
            return () => void keepHeard.delete(onEvent);
        },
        signedKeepAnswer: (of, yes, shown_ms) =>
            turned("signedKeepAnswer", { session: of.session, ask: of.ask, yes, shown_ms }, () => {
                // (In the supervisor's own order: the answer's shape, a yes that came too soon, then whether such a question is up.)
                if (typeof of.ask !== "number" || (yes && (typeof shown_ms !== "number" || Number.isNaN(shown_ms)))) return "not-a-line";
                if (yes && shown_ms < SHOWN_AT_LEAST_MS) return "too-soon";
                const up = keepAsks.find((one) => one.session === of.session && one.ask === of.ask);
                if (!up) return "not-asked";
                keepAsks = keepAsks.filter((one) => one !== up);
                // (A no changes nothing.)
                if (!yes) return undefined;
                // AT A YES THE FIGURES ARE WORKED OUT AGAIN. More would go than was shown: nothing is written, and the
                // question is put once more with the new figures, after this answer. Else the settings are written.
                const more = keepThen.get(up.app);
                keepThen.delete(up.app);
                if (more) afterAnswer(() => void putKeep(up.app, up.was, up.asked, more, true));
                else {
                    data.keep = { ...up.asked };
                    // (The settings are written: the question the yes was given to is over, said after this answer, as
                    // the dock's door says it when the supervisor has answered the app's page.)
                    afterAnswer(() => tellKeep({ kind: "dock-signed-keep-over", session: up.session, ask: up.ask }));
                }
                return undefined;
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
        /**
         * AN APP'S PAGE ASKS to act in the background, with its reason (the plugin's `background_ask`). An app that was
         * asked before is answered from its row, with no question: undefined. An app whose question is up asks nobody
         * a second time: that question's number. Else the question is put to whoever listens, and its number said.
         */
        backgroundAsk(app: string, reason: string): number | undefined {
            if (data.background.some((row) => row.app === app)) return undefined;
            const up = asks.find((one) => one.app === app);
            if (up) return up.ask;
            const asked: BackgroundAsked = { kind: "dock-background-ask", session: SESSION, ask: ++lastAsk, app, reason };
            asks = [...asks, asked];
            tell(asked);
            return asked.ask;
        },
        /** The call a question was asked in ended before the person answered: the question is over, and nothing is kept. */
        backgroundOver(ask: number) {
            const up = asks.find((one) => one.ask === ask);
            if (!up) return;
            asks = asks.filter((one) => one !== up);
            tell({ kind: "dock-background-over", session: up.session, ask });
        },
        /**
         * AN APP SUBMITS A TRANSACTION IN THE BACKGROUND, with its own words for it. Only an app whose switch is on
         * can: for any other (off, or never asked) nothing is submitted, nobody is told, and this says false.
         */
        backgroundAct(app: string, words: string, how: { at?: number; fuel?: string; applied?: boolean } = {}): boolean {
            if (!data.background.some((row) => row.app === app && row.on)) return false;
            const event: BackgroundActed = { kind: "dock-background-acted", session: SESSION, app, at: how.at ?? Date.now(), fuel: how.fuel ?? "0", applied: how.applied ?? true, words };
            for (const hear of [...acts]) hear({ ...event });
            return true;
        },
        /** The questions that are up, in the order they were asked. */
        get backgroundAsking() {
            return asks.map((one) => ({ ...one }));
        },
        /**
         * A PAGE OF AN APP THAT HOME CARRIES READS THE RECORD of what this browser sent (the page library's
         * `signedLog`). An app that has leave is answered, with no question: undefined. An app whose line says no is
         * asked about again only where the page says the person pressed (`pressed`), and no sooner than a minute after
         * that line was written: else undefined. An app whose question is up has that question: its number. Else the
         * question is put to whoever listens, and its number said.
         */
        signedAsk(app: string, pressed = false): number | undefined {
            const line = data.signed.find((one) => one.app === app);
            if (line && (line.allowed || !pressed || Date.now() - line.at < ASK_AGAIN_MS)) return undefined;
            const up = signedAsks.find((one) => one.app === app);
            if (up) return up.ask;
            const asked: SignedAsked = { kind: "dock-signed-ask", session: SESSION, ask: ++lastSignedAsk, app };
            signedAsks = [...signedAsks, asked];
            tellSigned(asked);
            return asked.ask;
        },
        /** Nobody answered that question in the supervisor's time for one: it is over, and no line is written. */
        signedOver(ask: number) {
            const up = signedAsks.find((one) => one.ask === ask);
            if (!up) return;
            signedAsks = signedAsks.filter((one) => one !== up);
            tellSigned({ kind: "dock-signed-over", session: up.session, ask });
        },
        /** The questions "may this app read the record?" that are up, in the order they were put. */
        get signedAsking() {
            return signedAsks.map((one) => ({ ...one }));
        },
        /**
         * A PAGE OF AN APP THAT HOME CARRIES ASKS FOR SETTINGS THAT LOWER A LIMIT (the page library's `signedKeep`):
         * `asked`, and what they would take away today (`removes`: the supervisor's own figures). The question is put to
         * whoever listens, with the settings that hold, and its number said. An app whose question is up has that
         * question: its number, and nobody is asked a second time. `how.then`: what the supervisor will find would go
         * when it works the figures out again at the person's yes, where that is more (it then asks once more).
         * `how.again`: this IS that second asking, as it comes after a yes.
         */
        signedKeepAsk(app: string, asked: SignedKeep, removes: SignedRemoves, how: { then?: SignedRemoves; again?: boolean } = {}): number | undefined {
            const up = keepAsks.find((one) => one.app === app);
            if (up) return up.ask;
            if (how.then) keepThen.set(app, how.then);
            else keepThen.delete(app);
            return putKeep(app, { ...data.keep }, asked, removes, how.again === true);
        },
        /** Nobody answered that question in the supervisor's time for one: it is over, and nothing is changed. */
        signedKeepOver(ask: number) {
            const up = keepAsks.find((one) => one.ask === ask);
            if (!up) return;
            keepAsks = keepAsks.filter((one) => one !== up);
            tellKeep({ kind: "dock-signed-keep-over", session: up.session, ask });
        },
        /** The questions "keep less history on this device?" that are up, in the order they were put. */
        get signedKeepAsking() {
            return keepAsks.map((one) => ({ ...one }));
        },
        /**
         * THE SUPERVISOR SAYS THAT A TRANSACTION WAS APPLIED AS AN ACCOUNT WHICH THIS BROWSER DID NOT SEND: it has a
         * row (written once for an id), and whoever listens is told, as it was said, with the row's place (the account
         * is the sample's own unless another is named; an id said twice is told twice: what is made of that is Home's).
         * TOLD AS HOME'S READER READS THE FRAME'S NOTICE (signed-wire.ts `elsewhereOf`, the one reader there is): one
         * that is not in its shape is told to nobody, as the dock's door drops it; the account is a name of any length
         * the chain takes.
         */
        signedSeen(id: string, how: { account?: string; block?: number; at?: number; name?: string } = {}) {
            const row = found(id, how);
            const event = elsewhereOf({ kind: "dock-signed-elsewhere", session: SESSION, account: row.account, id, block: how.block ?? row.block, at: how.at ?? row.at, name: row.name });
            if (!event) return;
            for (const hear of [...elsewhere]) hear({ ...event });
        },
        /** ONE WAS FOUND WHILE HOME WAS CLOSED (another app's page was open): a row, and nobody is told. Home is given it when it asks what was missed. */
        signedFound(id: string, how: { account?: string; block?: number; at?: number; name?: string } = {}) {
            found(id, how);
        },
        /** What the supervisor's frame says it answers of the record (its hello's `answers`): what it does not name it does not have. Whoever watches the list is handed it as it is then. */
        names(calls: readonly string[]) {
            named = [...calls];
            said("signedList");
        },
        /** What the supervisor refuses from here on, whatever is asked: nothing changes. No `why`: it refuses that no longer. */
        refuse<What extends Turned>(what: What, why?: WhyOf<What>) {
            if (why === undefined) refusals.delete(what);
            else refusals.set(what, why);
        },
        /**
         * THE SUPERVISOR'S FRAME GOES BEFORE ITS WORD on what is asked of it from here on (the page is being left, and
         * the frame with it): it is heard, nothing is done, and no word comes. `is` false: it answers again.
         */
        lose(what: Turned, is: boolean) {
            if (is) lost.add(what);
            else lost.delete(what);
        },
        /** What the person did, in order; and each "Try again" pressed on a value that failed. */
        done,
        retried,
        /** As at the start: the sample, every value answered, nothing done. Whoever watches is handed it. */
        reset() {
            data = sample();
            named = NAMES;
            shown.clear();
            answers.clear();
            refusals.clear();
            lost.clear();
            done.length = 0;
            retried.length = 0;
            // (The questions that were up are over.)
            const were = asks;
            asks = [];
            for (const one of were) tell({ kind: "dock-background-over", session: one.session, ask: one.ask });
            const wereSigned = signedAsks;
            signedAsks = [];
            for (const one of wereSigned) tellSigned({ kind: "dock-signed-over", session: one.session, ask: one.ask });
            const wereKeep = keepAsks;
            keepAsks = [];
            keepThen.clear();
            for (const one of wereKeep) tellKeep({ kind: "dock-signed-keep-over", session: one.session, ask: one.ask });
            for (const value of [...open.keys()]) said(value);
        },
    };
};

/** The one dummy of a build: its hooks (`#hooks`), and the hand that puts them in a state. */
export const dummy = hooksDummy();
export const hooks: HomeHooks = dummy.hooks;
