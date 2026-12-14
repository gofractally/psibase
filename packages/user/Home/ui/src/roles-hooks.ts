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

/** What a send as an account becomes for one person (spec section 6; the account service's `sendOutcome`). */
export type Outcome = "refused" | "propose" | "propose-and-approve" | "approve-and-send";
export interface SendOutcome {
    outcome: Outcome;
    approvalsNeededAfter: number;
    canApprove: string[];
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
 * WHAT A SERVICE'S PLUGIN SAYS OF ITS OWN ACTION (`render`): its sentence, and, for each action it wraps, WHAT THE
 * OWNER OF THAT ACTION SAYS OF IT, asked by the plugin itself, which may do the same again. No sentence and nothing
 * inside: the service draws its action on its own approval page, which the dock frames as it always did.
 */
export interface Rendered {
    service: string;
    sentence: string;
    inner: Rendered[];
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
    /** What a send as `account` becomes for `person` (one level: the account's own record). */
    sendOutcome(account: string, person: string): Promise<SendOutcome>;
    /**
     * WRAP (every auth service's plugin has it): "to act as `account`, what is sent instead of these actions?". The
     * answer is the actions THE NEXT ACCOUNT DOWN THE PATH must send. A service whose account can simply sign
     * answers the actions unchanged.
     */
    wrap(account: string, actions: Action[]): Promise<Action[]>;
    /**
     * RENDER (every service's plugin has it): the service's own description of its action, in which it has asked
     * the owner of each action inside to describe that one in turn.
     */
    render(action: Action): Promise<Rendered>;
    /** "Is `account` working on sending this action?", routed to its auth service. Undefined: it has no answer, and nothing is shown. */
    workingOn(account: string, action: Action): Promise<WorkingOn | undefined>;
    /** `sendPreApproved(id)`: an unsigned transaction whose only action's sender is the account; charged to it. */
    sendPreApproved(id: number): Promise<{ sent: boolean }>;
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
     * THE PERSON SIGNS ONE TRANSACTION of the actions the relay ended in (roles-core.ts `relayed`). `id`: the
     * number the account in use's service gave what now waits there.
     */
    sign(person: string, actions: Action[]): Promise<{ id: number }>;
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
const PERSON: Role[] = [role("acme-treasury", "approve", { deeper: true, waiting: 2 }), role("family", "propose"), role("book-club", "approve"), role("psibase-news", "view", { public: true })];
const OF_ROLE: Record<string, Role[]> = {
    // (TWO DIFFERENTLY-RULED LAYERS: Acme Treasury is a shared account; the Dockers Union, where Acme Treasury holds a
    // seat, decides by a weighted vote, at another auth service.)
    "acme-treasury": [role("payroll", "approve", { via: "acme-treasury", owned: true }), role("www.acme", "approve", { via: "acme-treasury", owned: true }), role("dockers-union", "approve", { via: "acme-treasury", authService: UNION })],
};
/** Each account's record, by the story: approvals needed, and who else can approve. An owned account is decided where its owner is. */
const RECORD: Record<string, { needed: number; others: string[]; level: Level }> = {
    "acme-treasury": { needed: 2, others: ["bob", "carol"], level: "approve" },
    payroll: { needed: 2, others: ["bob", "carol"], level: "approve" },
    "www.acme": { needed: 2, others: ["bob", "carol"], level: "approve" },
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
    // (A person's own service: they can simply sign, the actions come back as they are. An account of the story:
    // its service's one action, holding the actions it was asked about. THE SAME ARRAY means "unchanged".)
    wrap: (account, actions) => {
        const says = SAYS[account];
        return Promise.resolve(says ? [{ sender: "", service: says.service, method: says.method, data: { account, actions } satisfies Wrapped }] : actions);
    },
    render: async (action) => {
        const inside = wrappedIn(action);
        if (!inside) return { service: action.service, sentence: "", inner: [] };
        return { service: action.service, sentence: SAYS[inside.account]?.sentence(action.sender) ?? "", inner: await Promise.all(inside.actions.map((a) => roles.render(a))) };
    },
    sign: (_person, actions) => {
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
    sendOutcome: (account, _person) => {
        const record = RECORD[account] ?? { needed: 1, others: [], level: "none" as Level };
        if (removedFrom.has(account) || record.level === "view" || record.level === "none") return ok({ outcome: "refused" as const, approvalsNeededAfter: record.needed, canApprove: record.others });
        if (record.level === "propose") return ok({ outcome: "propose" as const, approvalsNeededAfter: record.needed, canApprove: record.others });
        if (record.needed > 1) return ok({ outcome: "propose-and-approve" as const, approvalsNeededAfter: record.needed - 1, canApprove: record.others });
        return ok({ outcome: "approve-and-send" as const, approvalsNeededAfter: 0, canApprove: record.others });
    },
    sendPreApproved: (id) => {
        const at = proposed.findIndex((x) => x.id === id);
        if (at >= 0) proposed.splice(at, 1);
        return ok({ sent: true });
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
