// THE ONE HOOKS MODULE OF ROLES. Everything Home knows of roles (shared accounts: who may use an account, at what
// level, what waits, what a send in a role becomes) it asks HERE and nowhere else. Today the answers are DUMMY DATA,
// the story of the mock (agents/app/roles-ui-mock, HOOKS.md "Round 2"), in the names and shapes of the services
// (agents/app/notes/roles/service-contract-point1.md); when the account service and the role registry are on the
// chain, THIS FILE is replaced and nothing else in Home changes.
//
// Every shape is a schema type: account names, enums, counts, times. No JSON text, no hex.
//
// NO APP IS NAMED IN HOME FOR THIS: an account's "Sign-in & security" page lives at the account's own auth service,
// whichever the accounts service says that is (`authServiceOf`). The names below are the dummy story's data.

/** What a person may do as an account. The level at a depth of a path is the lowest along it (roles-core.ts). */
export type Level = "none" | "view" | "propose" | "approve";

/**
 * An account somebody may adopt, as the registry lists it (`roles+1` `rolesOf`: service-contract-point1.md) for a
 * person or for the role in use. NO DISPLAY NAME: that is a profile's (`nameOf`, below, is Home's own question).
 * `level` is the lowest along the way to it.
 */
export interface Role {
    account: string;
    /** The auth service that keeps the account's record. */
    authService: string;
    level: Level;
    /** Anyone may view it. */
    public: boolean;
    /** Owned outright by `via`. */
    owned: boolean;
    /** Reached only through this other account (it lists that account, not the person). */
    via?: string;
    /** It has roles of its own. */
    deeper: boolean;
    /** How many proposals of it await the asker. */
    waiting: number;
}

/**
 * AN ACTION, as the dock carries it from one plugin to the next: who sends it, the service and the method it is
 * for, and the method's argument AS THAT SERVICE PACKED IT. THE DOCK READS NONE OF THE ARGUMENT: only the service
 * that owns the action knows what is in it (another service's action, wrapped, or a payment).
 */
export interface Action {
    sender: string;
    service: string;
    method: string;
    /** The service's own packed argument. Never read by the dock; compared only for "the same". */
    data: unknown;
}
/**
 * AN AUTH SERVICE'S OWN ASK PAGE for a send as one of its accounts: the service, and the page of it. The dock puts
 * it in its one window, as it puts any plugin's ask, AND HANDS IT THE WHOLE of what the account is to send: only an
 * account's own auth service is handed that (roles-core.ts `mayHandWhole`).
 */
export interface AskPage {
    service: string;
    path: string;
}
/**
 * WHAT A LAYER'S AUTH SERVICE ANSWERS, and it is one of two: THE ACTION ITS PARENT on the stack must send (the
 * unwinding goes on), or A SET OF KEYS and how many of them it takes (it ends here, if the vault holds enough of
 * them: the vault signs and the transaction goes out). A person's passkey account is 1 of 1; nothing about the
 * bottom of the stack is special.
 */
export type Answer = { parentAction: Action } | { keys: string[]; needed: number };
/** What `wrap` says: its answer at once (nothing to ask: the step passes without stopping), or the service's own page to ask on. */
export type Wrap = { answer: Answer } | { page: AskPage };
/** What an auth service's page is handed: the account it is asked about, its parent on the stack, and THE WHOLE of what the account is to send. */
export interface Handed {
    account: string;
    /** The parent on the stack: who is to send what the page answers. None: the account is the person, who signs. */
    parent: string | undefined;
    whole: Action[];
}
/** Whether an account is working on sending an action, as its auth service says it; a line of its own and where it shows it. */
export interface WorkingOn {
    state: "waiting" | "sent" | "closed";
    line: string;
    link: { app: string; path: string };
}

/** One thing an app sent as an account that waits for approval (the host's optional question). */
export interface Waiting {
    id: number;
    account: string;
    title: string;
    progress: string;
    /** Where the account's own service shows it. */
    link: { app: string; path: string };
}

/** The account service's event 6. */
export interface MembersChanged {
    account: string;
    added: string[];
    removed: string[];
    changed: string[];
}

export interface RolesHooks {
    // ---- the registry and the account service (psibase-ea's; names and shapes as service-contract-point1.md) ----
    /** REGISTRY: the accounts `who` (a person, or the role in use) may adopt. */
    rolesOf(who: string): Promise<Role[]>;
    /** A number only: how many proposals of `role` await `person`. */
    waitingCount(person: string, role: string): Promise<number>;
    /**
     * WRAP (EVERY account's auth service has it, a person's own included): "to act as `account`, what is sent instead
     * of these actions?", told its PARENT on the stack the person entered (none: the account is the person). THE
     * SERVICE HAS THE LAST SAY, and whether it asks on its own page (`page`) or answers at once is its own
     * business: the dock keeps no list of which does which. Its page answers the action the parent must send.
     */
    wrap(account: string, actions: Action[], parent: string | undefined): Promise<Wrap>;
    /**
     * THE SERVICE'S PAGE IS OPENED in the frame the dock made for it, handed what it may see, and heard: the
     * actions it answers when the person goes on. (Never called for a page that is not the account's own auth
     * service's: the dock's rule, not this module's.)
     */
    openPage(frame: HTMLIFrameElement, page: AskPage, handed: Handed): Promise<Answer>;
    /** The page is told that the vault cannot satisfy the keys it answered (`held` of them, of `needed`): IT says why, in its own words. Nothing was sent. */
    pageTold(frame: HTMLIFrameElement, short: { needed: number; held: number }): void;
    /** "Is `account` working on sending this action?", routed to its auth service. Undefined: it has no answer, and nothing is shown. */
    workingOn(account: string, action: Action): Promise<WorkingOn | undefined>;
    /** An account's members changed (event 6). Returns the way to stop hearing. Subscribed, never polled. */
    onMembersChanged(heard: (change: MembersChanged) => void): () => void;
    // ---- Home's own (absent from the services by design) ----
    /** The account's name for people: its profile's, where it has one; else the account. */
    nameOf(account: string): string;
    /**
     * THE AUTH SERVICE OF AN ACCOUNT, as the accounts service has it. It is where the account's own "Sign-in &
     * security" page lives, and the one app the dock frames for the account in use without its being in anybody's
     * list (arrive.ts `mayFrame`). Undefined: no such account, or no answer.
     */
    authServiceOf(account: string): Promise<string | undefined>;
    /**
     * THE VAULT SIGNS ONE TRANSACTION of the actions the relay ended at, with the keys that satisfy the set the
     * layer answered, and it goes out. `id`: the number the account in use's service gave what now waits there.
     */
    sign(person: string, actions: Action[], keys: string[]): Promise<{ id: number }>;
    /** THE VAULT: which of these keys it holds. */
    vaultHolds(keys: string[]): Promise<string[]>;
    /** THE HOST'S OPTIONAL QUESTION: what is waiting that `app` sent as `account`. */
    sentAndWaiting(account: string, app: string): Promise<Waiting[]>;
}

// ---------------------------------------------------------------------
// THE DUMMY STORY (roles-ui-mock/mock/hooks2.js). The person is whoever is signed in: the story's "alice".

const NAMES: Record<string, string> = { "dockers-union": "Dockers Union", "acme-treasury": "Acme Treasury", payroll: "Payroll", "www.acme": "www.acme", family: "Family", "book-club": "Book Club", "psibase-news": "psibase-news" };
/** The story's two auth services: a shared account ("N of M approve"), and a union that votes by weight. */
const SHARED = "auth-roles";
const UNION = "union-vote";
const role = (account: string, level: Level, more: Partial<Role> = {}): Role => ({ account, authService: SHARED, level, public: false, owned: false, deeper: false, waiting: 0, ...more });
/** The roles of the person (any account that is not one of the story's roles), and of each role. */
const PERSON: Role[] = [role("acme-treasury", "approve", { deeper: true, waiting: 2 }), role("family", "propose"), role("book-club", "approve"), role("psibase-news", "view", { public: true }), role("dockers-union", "approve", { authService: UNION })];
const OF_ROLE: Record<string, Role[]> = {
    // (TWO DIFFERENTLY-RULED LAYERS: Acme Treasury is a shared account; the Dockers Union, where Acme Treasury holds a
    // seat, decides by a weighted vote, at another auth service. REACHABLE TWO WAYS: the person holds a seat of the
    // union too, and it is listed once for each way.)
    "acme-treasury": [role("payroll", "approve", { via: "acme-treasury", owned: true }), role("www.acme", "approve", { via: "acme-treasury", owned: true }), role("dockers-union", "approve", { via: "acme-treasury", authService: UNION })],
};
/** Each account's record, by the story: approvals needed, and who else can approve. An owned account is decided where its owner is. */
const RECORD: Record<string, { needed: number; others: string[]; level: Level; owned?: boolean }> = {
    "acme-treasury": { needed: 2, others: ["bob", "carol"], level: "approve" },
    payroll: { needed: 2, others: ["bob", "carol"], level: "approve", owned: true },
    "www.acme": { needed: 2, others: ["bob", "carol"], level: "approve", owned: true },
    family: { needed: 1, others: ["mom", "dad"], level: "propose" },
    "book-club": { needed: 1, others: ["erin", "frank"], level: "approve" },
    "psibase-news": { needed: 1, others: ["dan"], level: "view" },
    "dockers-union": { needed: 1, others: ["harbour-crew", "crane-ops"], level: "approve" },
};
/**
 * How each account's own auth service words its action, to the seat that sends it: its service, the method that
 * wraps, and its one sentence.
 */
const SAYS: Record<string, { service: string; method: string; sentence: (seat: string) => string }> = {
    "acme-treasury": { service: SHARED, method: "propose", sentence: (seat) => `Propose for Acme Treasury. ${seat}'s approval is the first of 2; bob or carol must approve too, then it is sent.` },
    payroll: { service: SHARED, method: "propose", sentence: () => "Send for Payroll. Payroll is owned by Acme Treasury: what Acme Treasury sends for it is sent at once." },
    "www.acme": { service: SHARED, method: "propose", sentence: () => "Send for www.acme. www.acme is owned by Acme Treasury: what Acme Treasury sends for it is sent at once." },
    family: { service: SHARED, method: "propose", sentence: () => "Propose for Family. mom or dad must approve; 1 approval is needed." },
    "book-club": { service: SHARED, method: "propose", sentence: () => "Send for Book Club. 1 approval is needed, and this is it: it is sent straight away." },
    "psibase-news": { service: SHARED, method: "propose", sentence: () => "Viewers cannot send for psibase-news." },
    "dockers-union": { service: UNION, method: "motion", sentence: (seat) => `Open a motion at the Dockers Union. ${NAMES[seat] ?? seat}'s seat casts 25 of 100 votes for it; it passes at 60, and is sent when it does.` },
};
/** What the story's two auth services pack as their action's argument: the account, and the actions it is to send. Theirs alone to read. */
interface Wrapped {
    account: string;
    actions: Action[];
}
const wrappedIn = (action: Action): Wrapped | undefined => ((action.service === SHARED || action.service === UNION) && action.data && typeof action.data === "object" ? (action.data as Wrapped) : undefined);
/** (The dummy's own hand, below: an account whose `wrap` names a page of a service that is NOT its own.) */
const wrongPage = new Map<string, string>();
/** (The dummy's own hand: an account whose set of keys takes more than the one the story's vault holds.) */
const needsKeys = new Map<string, number>();

/**
 * THE STORY'S TWO ASK PAGES, drawn by hand into the frame the dock made (the story's services have no site). Each
 * says its own reading of what it was handed, asks the one thing only it needs, and answers its own action on
 * Continue. What a real service's page does at its own address.
 */
const dummyPage = (frame: HTMLIFrameElement, page: AskPage, handed: Handed): Promise<Answer> =>
    new Promise((resolve) => {
        const union = page.service === UNION;
        const own = !SAYS[handed.account];
        const draw = () => {
            const doc = frame.contentDocument;
            const view = frame.contentWindow as (Window & typeof globalThis) | null;
            if (!doc || !view) return;
            const sheet = new view.CSSStyleSheet();
            sheet.replaceSync(
                "body{margin:0;padding:16px;font:14px/1.45 system-ui,sans-serif;color:CanvasText;background:Canvas}h1{font-size:16px;margin:0 0 6px}p{margin:0 0 10px}ul{margin:0 0 12px;padding-left:18px}label{display:grid;gap:4px;margin:0 0 12px;font-size:12px}input{font:inherit;padding:6px 8px}button{font:inherit;padding:8px 14px;border-radius:8px;border:0;background:#2a6fdb;color:#fff}small{opacity:.7}:root{color-scheme:light dark}",
            );
            doc.adoptedStyleSheets = [sheet];
            const make = (tag: string, text: string, id?: string) => {
                const node = doc.createElement(tag);
                node.textContent = text;
                if (id) node.id = id;
                return node;
            };
            doc.body.dataset.service = page.service;
            doc.body.dataset.account = handed.account;
            // (What it was handed, for a walk to see: the whole of it, by each action's own service.)
            doc.body.dataset.whole = handed.whole.map((a) => a.service).join(",");
            const says = SAYS[handed.account];
            const list = doc.createElement("ul");
            list.id = "whole";
            // (Its reading of each action: another auth service's action by that service's own headline; an app's by the app.)
            for (const action of handed.whole) {
                const inside = wrappedIn(action);
                list.append(make("li", inside ? `${NAMES[inside.account] ?? inside.account}: ${SAYS[inside.account]?.sentence(action.sender) ?? ""}` : `What @${action.service} was asked to send (shown above, in its own words).`));
            }
            const field = doc.createElement("input");
            field.id = "note";
            field.value = union ? "Pay the printer" : "";
            const label = make("label", union ? "Motion title" : "Reason (optional)");
            label.append(field);
            const go = make("button", "Continue", "continue");
            // (A PERSON'S OWN SERVICE has nothing to wrap: it says what is signed, and answers it as it is.)
            if (own) {
                go.textContent = "Sign";
                // (Its account's keys: one passkey, 1 of 1. The dummy's hand, below, can make it a set the vault holds too few of.)
                const needed = needsKeys.get(handed.account) ?? 1;
                go.addEventListener("click", () => resolve({ keys: [`key-of-${handed.account}`, ...(needed > 1 ? [`key-of-${handed.account}#2`] : [])], needed }));
                return doc.body.replaceChildren(make("small", `@${page.service}`), make("h1", `Sign as ${handed.account}`, "headline"), make("p", "One transaction, signed with your key.", "sentence"), list, go);
            }
            go.addEventListener("click", () => resolve({ parentAction: { sender: "", service: page.service, method: says?.method ?? "propose", data: { account: handed.account, actions: handed.whole } satisfies Wrapped } }));
            doc.body.dataset.parent = handed.parent ?? "";
            doc.body.replaceChildren(make("small", union ? "Union Vote" : "Shared account"), make("h1", NAMES[handed.account] ?? handed.account, "headline"), make("p", says?.sentence(handed.parent ?? "") ?? "", "sentence"), list, label, go);
        };
        frame.addEventListener("load", draw, { once: true });
        frame.srcdoc = "<!doctype html><title>ask</title><body></body>";
    });
const isRole = (account: string) => account in NAMES;
/** The accounts the story has taken the person out of (`onMembersChanged`, fired by the dummy's own hand below). */
const removedFrom = new Set<string>();
const hearers = new Set<(change: MembersChanged) => void>();
let nextProposal = 54;
const proposed: { id: number; account: string; app: string; needed: number; have: number }[] = [];
/** The app whose action is innermost: the one the person was using. */
const targetOf = (action: Action): string => {
    const inside = wrappedIn(action);
    return inside?.actions[0] ? targetOf(inside.actions[0]) : action.service;
};

const ok = <T>(value: T): Promise<T> => Promise.resolve(structuredClone(value));

export const roles: RolesHooks = {
    nameOf: (account) => NAMES[account] ?? account,
    rolesOf: (who) => ok((isRole(who) ? (OF_ROLE[who] ?? []) : PERSON).filter((r) => !removedFrom.has(r.account))),
    waitingCount: (_person, account) => ok(PERSON.find((r) => r.account === account)?.waiting ?? 0),
    // (An account of the story is not on the chain: the story says its service. Any other is read from the accounts service.)
    authServiceOf: async (account) => {
        if (SAYS[account]) return SAYS[account].service;
        const reply = await fetch("/proxy/accounts/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ getAccount(accountName: "${account}") { authService } }`, cache: "no-store" });
        if (!reply.ok) return undefined;
        const named = ((await reply.json()) as { data?: { getAccount?: { authService?: unknown } | null } }).data?.getAccount?.authService;
        return typeof named === "string" && /^[a-z][a-z0-9-]{0,17}$/.test(named) ? named : undefined;
    },
    // (THE STORY'S SERVICES, each deciding for itself: an account owned outright has nothing to ask and answers at
    // once; a shared account and the union ask on their own pages; a person's own service asks before it signs.)
    wrap: async (account, actions, _parent) => {
        const says = SAYS[account];
        if (says && RECORD[account]?.owned) return { answer: { parentAction: { sender: "", service: says.service, method: says.method, data: { account, actions } satisfies Wrapped } } };
        const service = wrongPage.get(account) ?? says?.service ?? (await roles.authServiceOf(account)) ?? "";
        return { page: { service, path: `/ask.html?account=${encodeURIComponent(account)}` } };
    },
    openPage: (frame, page, handed) => dummyPage(frame, page, handed),
    pageTold: (frame, short) => {
        const doc = frame.contentDocument;
        if (!doc) return;
        const why = doc.getElementById("why") ?? doc.body.appendChild(doc.createElement("p"));
        why.id = "why";
        why.textContent = `Nothing was sent: this takes ${short.needed} of the account's keys, and this device holds ${short.held}.`;
    },
    // (The story's vault holds the one key of whoever is signed in: any account that is not one of the story's.)
    vaultHolds: (keys) => ok(keys.filter((key) => key.startsWith("key-of-") && !SAYS[key.slice("key-of-".length)] && !key.endsWith("#2"))),
    sign: (_person, actions, _keys) => {
        // (Each layer's own record of what now waits at it; the number answered is the account in use's.)
        let id = 0;
        const record = (action: Action): void => {
            const inside = wrappedIn(action);
            if (!inside) return;
            const rec = RECORD[inside.account] ?? { needed: 1, others: [], level: "none" as Level };
            id = nextProposal++;
            proposed.push({ id, account: inside.account, app: targetOf(action), needed: rec.needed, have: rec.level === "approve" && rec.needed > 1 ? 1 : 0 });
            inside.actions.forEach(record);
        };
        actions.forEach(record);
        return ok({ id });
    },
    workingOn: (account, _action) => {
        const waits = proposed.find((p) => p.account === account);
        if (!waits) return ok(undefined);
        const union = SAYS[account]?.service === UNION;
        return ok({ state: "waiting" as const, line: union ? "Vote open: 25 of 100 cast, 60 pass" : `${waits.have} of ${waits.needed} approved`, link: { app: SAYS[account]?.service ?? SHARED, path: `/?proposal=${waits.id}` } });
    },
    sentAndWaiting: (account, app) =>
        ok(
            proposed
                .filter((p) => p.account === account && p.app === app)
                .map((p) => ({ id: p.id, account: p.account, title: `Sent as ${NAMES[p.account] ?? p.account}`, progress: `${p.have} of ${p.needed} approved`, link: { app: SAYS[p.account]?.service ?? SHARED, path: `/?proposal=${p.id}` } })),
        ),
    onMembersChanged: (heard) => {
        hearers.add(heard);
        return () => void hearers.delete(heard);
    },
};

/**
 * THE DUMMY'S OWN HAND, for a walk and a demonstration: the story takes `who` out of `account`, and everybody who
 * listens is told, as the account service's event will tell them. Not part of `RolesHooks`: the real module has none.
 */
export const dummyRemoves = (account: string, who: string): void => {
    removedFrom.add(account);
    for (const heard of [...hearers]) heard({ account, added: [], removed: [who], changed: [] });
};
/** The dummy's own hand, for the walk's planted fault: `account`'s `wrap` names a page of `service`, which is not its own (undefined: its own again). */
export const dummyWrongPage = (account: string, service: string | undefined): void => {
    if (service) wrongPage.set(account, service);
    else wrongPage.delete(account);
};
/** The dummy's own hand: `account`'s own service answers a set that takes `needed` of its keys; the story's vault holds one. */
export const dummyNeedsKeys = (account: string, needed: number): void => void needsKeys.set(account, needed);
