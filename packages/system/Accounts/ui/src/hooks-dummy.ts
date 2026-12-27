// THE DUMMY HOOKS: the contract of hooks.ts answered from memory, with
// nothing random and no clock of its own, for the mock build and the unit
// tests. A watch is answered when it is opened and again whenever the
// dummy's world changes what it selects (by an intent of the page's, or by
// the test or the mock from outside): by itself, as a plugin answers. It keeps the rules the page can see: only an owner changes the
// owner or the manager; where several own an account a change waits for
// the others; an answer to another app's request is kept, a trust covers
// later requests, a request is answered once. The question and the box of
// a request are in the plugin's own words (a test holds them to
// packages/system/Accounts/client-plugin/src/lib.rs).
import type { About, Access, AccountsHooks, Asking, AskingPages, AuthService, Choice, Holder, Live, Outcome, Panel, Person, Profile, Related, ServiceState, Session, Slot, Slots, TrustedApp, TrustedPages, Waiting } from "./hooks";

/** The plugin's `question` and `always`. */
export const question = (app: string, account: string) => `Allow ${app} to replace the program of ${account}?`;
export const always = (app: string) => `Always trust ${app} for this`;
/** The plugin's words about an account's pages: to publish them (`pages_question`, `pages_note`, `pages_always`), and to take them down (`no_pages_question`, `no_pages_note`: no box). */
export const pagesQuestion = (app: string, account: string) => `Allow ${app} to publish the pages of ${account}?`;
export const pagesNote = (account: string) => `Everyone who opens ${account} gets these pages.`;
export const pagesAlways = (app: string, account: string) => `Always trust ${app} to publish the pages of ${account}`;
export const noPagesQuestion = (app: string, account: string) => `Allow ${app} to take down the pages of ${account}?`;
export const noPagesNote = (account: string) => `${account} will have no pages.`;
/** The kind of a trust to publish pages, as the plugin's rows carry it (the page hands it back and reads nothing from it). */
export const PAGES_KIND = 1;

// ------------------------------------------------------ the sample world
//
// THE OWNER'S MODEL, as data. An account has an OWNER and a MANAGER. Each
// is held by an individual account or by an auth service, and each is shown
// as its own holder (an ordinary account has the Keys service on both sides:
// its owner key and its signing key). What an auth service keeps
// for the account (keys, recovery, people, approvals) is that service's and
// is not here: only the one line it reports (`summary`), and the people who
// stand behind the slot so that the dummy can say who may act.

/** What holds a slot, in the dummy. */
export type Held = { account: string } | { service: string; summary: string };

/** One account of the dummy's world. */
export type Sample = {
    about: Omit<About, "canEdit">;
    created: number;
    createdBy?: string;
    invitedBy?: string;
    kind: "person" | "service";
    /** The account whose person signs in to this one with their own passkey ("": nobody does). */
    passkeyOf: string;
    owner: Held;
    manager: Held;
    /** The people behind the owner, and how many of them must agree. */
    owners: string[];
    ownersNeeded: number;
    /** The people behind the manager. */
    managers: string[];
    waiting: { slot: Slot; words: string }[];
    services: ServiceState;
};

/** A drawn icon, as an address: one stroke, a colour that reads on a light and on a dark card. */
const icon = (path: string) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#6b7ff0" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="${path}"/></svg>`)}`;
export const ICONS = {
    key: icon("M14.5 9.5a4 4 0 1 0-3.9 4.9L12 16h2v2h2v2h3v-3l-5.1-5.1a4 4 0 0 0 .6-2.4ZM9.5 9.5h.01"),
    people: icon("M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM3 19a6 6 0 0 1 12 0M16 5.2a3 3 0 0 1 0 5.6M17.5 14.3A6 6 0 0 1 21 19"),
    vote: icon("M5 13l4 4L19 7M4 21h16"),
};

/** The auth services of the dummy's network, without the addresses (those are for an account). */
export const AUTH_SERVICES: (Omit<AuthService, "page" | "panel"> & { hasPage: boolean; hasPanel: boolean; fresh: string })[] = [
    {
        service: "auth-sig",
        name: "Keys",
        icon: ICONS.key,
        words: "A key made from your passkey signs for the account.",
        publisher: "producers",
        backed: true,
        hasPage: true,
        hasPanel: true,
        fresh: "Passkey",
    },
    {
        service: "auth-multi",
        name: "Shared accounts",
        icon: ICONS.people,
        words: "Several people hold the account together.",
        publisher: "producers",
        backed: true,
        hasPage: true,
        hasPanel: true,
        fresh: "1 person",
    },
    {
        service: "union-vote",
        name: "Members' vote",
        icon: ICONS.vote,
        words: "The account does what its members vote.",
        publisher: "producers",
        backed: true,
        hasPage: true,
        hasPanel: false,
        fresh: "",
    },
    {
        service: "guard77",
        name: "Hardware Guard",
        icon: "",
        words: "Confirmed on a hardware key you plug in.",
        publisher: "guard77",
        backed: false,
        hasPage: true,
        hasPanel: true,
        fresh: "",
    },
    // In no listing: nothing is known of it but its account.
    { service: "tinyauth9", name: "tinyauth9", icon: "", words: "", publisher: "", backed: false, hasPage: false, hasPanel: false, fresh: "" },
];

/** The time of the samples: 2026-06-09 10:13:20 UTC. */
export const NOW = 1_781_000_000;
const DAY = 86_400;
const person = { passkeyOf: "", owners: [], ownersNeeded: 1, managers: [], waiting: [] };

/** The sample accounts: a person, a company several people share, a club, and one its creator still holds. */
export const sampleWorld = (): Record<string, Sample> => ({
    // An ordinary account: its person signs in with a passkey; nobody else manages it.
    alice1: {
        ...person,
        about: { displayName: "Alice Liddell", bio: "Curiouser and curiouser.", picture: "" },
        created: NOW - 400 * DAY,
        invitedBy: "bob42",
        kind: "person",
        passkeyOf: "alice1",
        owner: { service: "auth-sig", summary: "Passkey" },
        manager: { service: "auth-sig", summary: "Passkey" },
        services: { known: true, runs: false },
    },
    // A company: three people own it together, two manage it. It runs the shop.
    acme24: {
        ...person,
        about: { displayName: "Acme Inc.", bio: "Everything a coyote needs.", picture: "" },
        created: NOW - 200 * DAY,
        createdBy: "alice1",
        kind: "service",
        owner: { service: "auth-multi", summary: "3 people, any 2" },
        manager: { service: "auth-multi", summary: "2 people, any 1" },
        owners: ["alice1", "dave22", "erin33"],
        ownersNeeded: 2,
        managers: ["carol5", "frank8"],
        waiting: [{ slot: "manager", words: "Make @gina77 the manager. Asked by @dave22; 1 of the 2 approvals it needs." }],
        services: {
            known: true,
            runs: true,
            since: NOW - 60 * DAY,
            listing: {
                name: "Acme Shop",
                icon: "",
                publisher: "acme24",
                version: "1.4.2",
                words: "Anvils, rockets and giant magnets, delivered to the desert. Order, pay and follow your parcel.",
                contains: [
                    { account: "acme24", words: "The shop: what people open" },
                    { account: "acme-pay2", words: "Takes the payments" },
                    { account: "acme-track3", words: "Follows the parcels" },
                ],
                manage: "https://appstore.psinet.example/app/acme24",
            },
        },
    },
    // A club: its members vote (a service with no panel to show), and a service the producers do not stand behind manages it.
    croquet5: {
        ...person,
        about: { displayName: "Croquet Club", bio: "Flamingos welcome.", picture: "" },
        created: NOW - 90 * DAY,
        kind: "person",
        owner: { service: "union-vote", summary: "12 members, more than half" },
        manager: { service: "guard77", summary: "" },
        owners: ["alice1", "bob42", "carol5", "dave22", "erin33", "frank8", "gina77"],
        ownersNeeded: 4,
        managers: ["bob42"],
        services: { known: true, runs: false },
    },
    // An account alice1 created: its creator owns and manages it until that is changed. It runs a service nobody listed.
    teaparty3: {
        ...person,
        about: { displayName: "", bio: "", picture: "" },
        created: NOW - 10 * DAY,
        createdBy: "alice1",
        kind: "service",
        owner: { account: "alice1" },
        manager: { account: "alice1" },
        owners: ["alice1"],
        managers: ["alice1"],
        services: { known: true, runs: true, since: NOW - 9 * DAY },
    },
});
/** People of the world that have no page here, and what they call themselves. */
const OTHERS: Record<string, string> = { bob42: "Bob Dodgson", carol5: "Carol Reyes", dave22: "Dave Okafor", erin33: "Erin Sato", frank8: "", gina77: "Gina Park" };

export type DummyOptions = {
    network?: string;
    /** The signed-in account; "": nobody. */
    user?: string;
    /** What the signed-in account runs (the other samples keep their own). */
    services?: ServiceState;
    /** The world; `sampleWorld()` unless given. */
    world?: Record<string, Sample>;
    /** Why a change fails, by what `did` would say of it; null: it does not. */
    fails?: (did: string) => string | null;
    requests?: Asking[];
    trusted?: TrustedApp[];
    pageRequests?: AskingPages[];
    trustedPages?: TrustedPages[];
    /** The time, in seconds: fixed unless the caller moves it. */
    now?: () => number;
    /** The control panel of a service for a slot of an account: where it is. (The mock gives sample panels.) */
    panel?: (service: string, account: string, slot: Slot) => Panel;
    links?: Partial<AccountsHooks["links"]>;
    /** The page is shown inside Home (it then asks Home for a sign-in). */
    insideHome?: boolean;
};

/** The dummy, and what a test or the mock does to it from outside the page. */
export type Dummy = AccountsHooks & {
    /** Another app's plugin asks (as `set_code` of an app that is not trusted would); the request's id, or "" where it is trusted. */
    appAsks(app: string, account: string, size?: number): string;
    /** Another app's plugin asks to publish an account's pages (as `set_entry` would); the request's id, or "" where the app is trusted with that. */
    appPublishes(app: string, account: string, folderId: string): string;
    /** Another app's plugin asks to take an account's pages down: asked every time, whoever is trusted; the request's id. */
    appTakesDown(app: string, account: string): string;
    /** Brings a request to the front, as the client does when the plugin presents it. */
    present(id: string): void;
    signIn(user: string): void;
    /** Every call the page made that changes something, in order. */
    readonly did: string[];
    /** Every watch the page opened, in order: what it watches ("profile alice1", "requests"). */
    readonly watched: string[];
    /** The watches that are open now, in the order they were opened. */
    open(): string[];
    /**
     * WHAT A TEST SAYS OF THE ANSWERS (the page cannot tell): `followed` false, every answer from now on says
     * changes do not arrive by themselves; `pending`, every answer says something of it waits for the network;
     * `silent`, the world changes and no watch is answered until `silent` is false again (then all are).
     */
    say(what: { followed?: boolean; pending?: boolean; silent?: boolean }): void;
    /** Every open watch of `what` ("requests", "profile alice1") is handed this failure. */
    fail(what: string, error: string): void;
};

export const makeDummy = (options: DummyOptions = {}): Dummy => {
    const now = options.now ?? (() => NOW);
    let session: Session = { ready: true, user: options.user ?? "alice1", notice: "" };
    const world = options.world ?? sampleWorld();
    /** An account the world did not have is a person's, alone with its passkey. */
    const sample = (name: string): Sample =>
        (world[name] ??= {
            ...person,
            about: { displayName: OTHERS[name] ?? "", bio: "", picture: "" },
            created: NOW - 30 * DAY,
            kind: "person",
            passkeyOf: name,
            owner: { service: "auth-sig", summary: "Passkey" },
            manager: { service: "auth-sig", summary: "Passkey" },
            services: { known: true, runs: false },
        });
    if (session.user && options.services) sample(session.user).services = options.services;
    let requests: Asking[] = [...(options.requests ?? [])];
    let trusted: TrustedApp[] = [...(options.trusted ?? [])];
    let pageRequests: AskingPages[] = [...(options.pageRequests ?? [])];
    let trustedPages: TrustedPages[] = [...(options.trustedPages ?? [])];
    /** They are the decisions of the person signed in at first: the plugin says nothing of them to another. */
    const whose = session.user;
    const mine = () => session.user === whose;
    let nextRequest = 1;
    const did: string[] = [];
    const watched: string[] = [];

    const sessionHandlers = new Set<(session: Session) => void>();
    const presentHandlers = new Set<(request: string) => void>();
    const placeHandlers = new Set<(path: string) => void>();
    const listen = <T>(set: Set<T>, handler: T) => {
        set.add(handler);
        return () => void set.delete(handler);
    };
    // THE OPEN WATCHES: each is answered when it is opened, and again when the world changes (its answer is made
    // anew, and handed over if it is not what was said last).
    type Watching = { what: string; kind: string; answer: () => unknown; onItem: (item: Live<never>) => void; last?: string };
    const watching: Watching[] = [];
    const saying = { followed: true, pending: false, silent: false };
    const tell = (one: Watching) => {
        let item: Live<unknown>;
        try {
            item = { pending: saying.pending, followed: saying.followed, data: one.answer() };
        } catch (e) {
            item = { pending: false, followed: saying.followed, error: (e as Error).message };
        }
        const said = JSON.stringify(item);
        if (said === one.last) return;
        one.last = said;
        one.onItem(item as Live<never>);
    };
    const watch = <T>(kind: string, account: string, answer: () => T, onItem: (item: Live<T>) => void) => {
        const what = account ? `${kind} ${account}` : kind;
        watched.push(what);
        const one: Watching = { what, kind, answer, onItem: onItem as (item: Live<never>) => void };
        watching.push(one);
        if (!saying.silent) tell(one);
        return () => void watching.splice(watching.indexOf(one), 1);
    };
    /** The world changed: every open watch says what it selects now, if that is not what it said last. */
    const changed = () => {
        if (!saying.silent) for (const one of [...watching]) tell(one);
    };
    const exists = (name: string) => name in world || name in OTHERS;

    /** Why `user` may act as `account`. */
    const access = (user: string, account: string): Access => {
        const it = sample(account);
        if (user === account) return "self";
        if (it.passkeyOf === user) return "passkey";
        const only = (people: string[]) => people.length === 1 && people[0] === user;
        if (only(it.owners)) return only(it.managers) ? "owner-manager" : "owner";
        if (only(it.managers)) return "manager";
        return it.owners.includes(user) ? "owner-team" : it.managers.includes(user) ? "manager-team" : "none";
    };
    const owns = (user: string, account: string) => ["self", "passkey", "owner-manager", "owner", "owner-team"].includes(access(user, account));
    const personOf = (name: string): Person => ({ account: name, displayName: name in world ? world[name].about.displayName : (OTHERS[name] ?? ""), picture: name in world ? world[name].about.picture : "", you: name === session.user });
    const serviceOf = (service: string, account: string, slot?: Slot): AuthService => {
        const { hasPage, hasPanel, fresh: _fresh, ...known } = AUTH_SERVICES.find((one) => one.service === service) ?? { service, name: service, icon: "", words: "", publisher: "", backed: false, hasPage: false, hasPanel: false, fresh: "" };
        return {
            ...known,
            page: hasPage ? `https://${service}.psinet.example/#/${account}` : "",
            // Only a service the producers stand behind is ever shown inside the page.
            ...(slot && hasPanel && known.backed ? { panel: options.panel?.(service, account, slot) ?? { address: `about:blank#${service}/${account}/${slot}`, origin: "null" } } : {}),
        };
    };
    const holderOf = (held: Held, account: string, slot: Slot): Holder => ("account" in held ? { kind: "account", person: personOf(held.account) } : { kind: "service", service: serviceOf(held.service, account, slot), summary: held.summary });
    const does = (what: string) => {
        did.push(what);
        const failure = options.fails?.(what);
        if (failure) throw new Error(failure);
    };

    return {
        did,
        watched,
        session: () => session,
        onSession: (handler) => {
            handler(session);
            return listen(sessionHandlers, handler);
        },
        network: async () => options.network ?? "psinet",

        now,

        watchProfile: (account, onItem) =>
            watch<Profile>("profile", account, () => {
            const it = sample(account);
            const how = access(session.user, account);
            const accounts: Related[] = Object.keys(world)
                .filter((other) => other !== account)
                .map((other) => ({ account: other, relation: access(account, other) }))
                .filter((row): row is Related => !["self", "passkey", "none"].includes(row.relation));
            return {
                account,
                about: { ...it.about, canEdit: how !== "none" },
                created: it.created,
                createdBy: it.createdBy,
                invitedBy: it.invitedBy,
                kind: it.kind,
                access: how,
                accounts,
            };
            }, onItem),
        saveAbout: async (account, about) => {
            does(`about ${account} ${JSON.stringify([about.displayName, about.bio])}`);
            if (access(session.user, account) === "none") throw new Error(`You may not act as ${account}.`);
            sample(account).about = { ...sample(account).about, ...about };
            changed();
        },

        watchSlots: (account, onItem) =>
            watch<Slots | null>(
                "slots",
                account,
                () => {
                    const it = sample(account);
                    const may = owns(session.user, account);
                    return {
                        owner: holderOf(it.owner, account, "owner"),
                        manager: holderOf(it.manager, account, "manager"),
                        canChange: { owner: may, manager: may },
                        ...(it.waiting.length ? { waiting: it.waiting.map((one) => ({ ...one })) } : {}),
                    };
                },
                onItem,
            ),
        watchAuthServices: (account, onItem) => watch<AuthService[]>("auth-services", account, () => AUTH_SERVICES.map((one) => serviceOf(one.service, account)), onItem),
        watchPerson: (name, onItem) => watch<Person | null>("person", name, () => (exists(name) ? personOf(name) : null), onItem),
        changeSlot: async (account, slot, to: Choice): Promise<Outcome> => {
            does(`change ${account} ${slot} ${to.kind === "account" ? `@${to.account}` : to.service}`);
            const it = sample(account);
            if (!owns(session.user, account)) throw new Error(`Only the owner of ${account} can change this.`);
            if (to.kind === "account" && !exists(to.account)) throw new Error(`No account is named ${to.account}.`);
            if (to.kind === "service" && !AUTH_SERVICES.some((one) => one.service === to.service)) throw new Error("The network has no such service.");
            const name = to.kind === "account" ? `@${to.account}` : AUTH_SERVICES.find((one) => one.service === to.service)!.name;
            if (it.ownersNeeded > 1) {
                it.waiting = [...it.waiting, { slot, words: `Make ${name} the ${slot}. Asked by @${session.user}; 1 of the ${it.ownersNeeded} approvals it needs.` }];
                changed();
                return { applied: false };
            }
            const held: Held = to.kind === "account" ? { account: to.account } : { service: to.service, summary: AUTH_SERVICES.find((one) => one.service === to.service)!.fresh };
            // An account that takes a slot stands behind it alone; a service starts with the one who chose it.
            const people = to.kind === "account" ? [to.account] : [session.user];
            if (slot === "owner") Object.assign(it, { owner: held, owners: people, passkeyOf: "" });
            else Object.assign(it, { manager: held, managers: people });
            changed();
            return { applied: true };
        },

        watchServices: (account, onItem) => watch<ServiceState>("services", account, () => sample(account).services, onItem),

        watchRequests: (onItem) => watch<Asking[]>("requests", "", () => (mine() ? [...requests] : []), onItem),
        answerRequest: async (id, allow, forever) => {
            const request = requests.find((r) => r.id === id);
            const pages = pageRequests.find((r) => r.id === id);
            does(`answer ${id} ${allow ? "allow" : "refuse"}${forever ? " always" : ""}`);
            if (pages) {
                // (The plugin's rule: taking pages down has no "always", and the request waits on.)
                if (allow && forever && !pages.always) throw new Error("Taking an account's pages down is asked every time: no app is always trusted with it.");
                pageRequests = pageRequests.filter((r) => r.id !== id);
                // A trust of its own: nothing is added to the apps trusted with the program.
                if (allow && forever) trustedPages = [...trustedPages.filter((t) => t.account !== pages.account || t.app !== pages.app), { account: pages.account, app: pages.app, kind: PAGES_KIND, since: now() }];
                changed();
                return;
            }
            if (!request) throw new Error("that request is not waiting any more");
            requests = requests.filter((r) => r.id !== id);
            if (allow && forever) trusted = [...trusted.filter((t) => t.account !== request.account || t.app !== request.app), { account: request.account, app: request.app, since: now() }];
            changed();
        },
        watchTrusted: (onItem) => watch<TrustedApp[]>("trusted", "", () => (mine() ? [...trusted] : []), onItem),
        distrust: async (account, app) => {
            does(`distrust ${account} ${app}`);
            trusted = trusted.filter((t) => t.account !== account || t.app !== app);
            changed();
        },
        watchPageRequests: (onItem) => watch<AskingPages[]>("pageRequests", "", () => (mine() ? [...pageRequests] : []), onItem),
        watchTrustedPages: (onItem) => watch<TrustedPages[]>("trustedPages", "", () => (mine() ? [...trustedPages] : []), onItem),
        // (One request by its id, of whichever list: an id is of one. Null: none waits under it, or it is another person's.)
        watchRequest: (id, onItem) =>
            watch<Waiting | null>(
                "request",
                id,
                () => {
                    const about = mine() ? requests.find((r) => r.id === id) : undefined;
                    if (about) return { about: "program", request: about };
                    const pages = mine() ? pageRequests.find((r) => r.id === id) : undefined;
                    return pages ? { about: "pages", request: pages } : null;
                },
                onItem,
            ),
        distrustEntry: async (account, app, kind) => {
            does(`distrust-entry ${account} ${app} ${kind}`);
            trustedPages = trustedPages.filter((t) => t.account !== account || t.app !== app || t.kind !== kind);
            changed();
        },

        onPresent: (handler) => listen(presentHandlers, handler),
        // (The mock is one file opened from disk: its address names a place after `#`, and no Home shows it.)
        home: {
            addressing: "fragment",
            leaving: () => false,
            inside: () => options.insideHome === true,
            askSignIn: () => void did.push("ask Home to sign in"),
            onPlace: (handler) => listen(placeHandlers, handler),
        },
        links: { signIn: () => "#sign-in", listInStore: (account) => `https://appstore.psinet.example/publish/${account}`, ...options.links },
        // (The approval page on a page of its own: not inside Home. Its presses are written down, and lead nowhere.)
        own: {
            tab: () => options.insideHome !== true,
            signIn: () => void did.push("sign in"),
            chooseAccount: () => void did.push("choose the account"),
            siteOf: (app) => `https://${app}.psinet.example/`,
        },

        appAsks: (app, account, size = 48_211) => {
            if (trusted.some((t) => t.account === account && t.app === app)) return "";
            const id = `request-${nextRequest++}`;
            requests = [...requests, { id, app, account, codeHash: "5d".repeat(32), size, question: question(app, account), always: always(app), askedAt: now() }];
            changed();
            return id;
        },
        appPublishes: (app, account, folderId) => {
            if (trustedPages.some((t) => t.account === account && t.app === app && t.kind === PAGES_KIND)) return "";
            const id = `request-${nextRequest++}`;
            pageRequests = [...pageRequests, { id, app, account, question: pagesQuestion(app, account), note: pagesNote(account), always: pagesAlways(app, account), folderId, askedAt: now() }];
            changed();
            return id;
        },
        appTakesDown: (app, account) => {
            const id = `request-${nextRequest++}`;
            pageRequests = [...pageRequests, { id, app, account, question: noPagesQuestion(app, account), note: noPagesNote(account), always: "", folderId: "", askedAt: now() }];
            changed();
            return id;
        },
        present: (id) => presentHandlers.forEach((handler) => handler(id)),
        signIn: (user) => {
            session = { ...session, user };
            sessionHandlers.forEach((handler) => handler(session));
        },
        open: () => watching.map((one) => one.what),
        say: (what) => {
            Object.assign(saying, what);
            changed();
        },
        fail: (what, error) => {
            for (const one of watching.filter((it) => it.what === what)) {
                one.last = undefined;
                one.onItem({ pending: false, followed: saying.followed, error } as Live<never>);
            }
        },
    };
};
