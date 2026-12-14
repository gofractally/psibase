// THE ONE HOOKS MODULE OF ROLES. Everything Home knows of roles (shared accounts: who may use an account, at what
// level, what waits, what a send in a role becomes) it asks HERE and nowhere else. Today the answers are DUMMY DATA,
// the story of the mock (agents/app/roles-ui-mock, HOOKS.md "Round 2"), in the names and shapes of the services
// (agents/app/notes/roles/service-contract-point1.md); when the account service and the role registry are on the
// chain, THIS FILE is replaced and nothing else in Home changes.
//
// Every shape is a schema type: account names, enums, counts, times. No JSON text, no hex.
//
// NO APP OR SERVICE IS NAMED IN HOME FOR THIS: where an account's "Sign-in & security" page lives is this module's
// answer (`page`), given by the account's own service. The names below are the dummy story's data.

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
    /** How many approvals the account's record needs (`record(account).approvalsNeeded`). */
    approvalsNeeded(account: string): Promise<number>;
    /** Propose (with the person's approval when they are an approver). The person's own send. `lifetime`: seconds. */
    propose(account: string, app: string, reason: string, lifetime: number): Promise<{ id: number }>;
    /** Approve: the person's own send. `complete`: the needed approvals are now there. */
    approve(id: number): Promise<{ complete: boolean }>;
    /** `sendPreApproved(id)`: an unsigned transaction whose only action's sender is the account; charged to it. */
    sendPreApproved(id: number): Promise<{ sent: boolean }>;
    /** An account's members changed (event 6). Returns the way to stop hearing. Subscribed, never polled. */
    onMembersChanged(heard: (change: MembersChanged) => void): () => void;
    // ---- Home's own (absent from the services by design) ----
    /** The account's name for people: its profile's, where it has one; else the account. */
    nameOf(account: string): string;
    /** Where an account's own "Sign-in & security" page lives: its account service's answer. */
    page(account: string): Promise<{ app: string; path: string }>;
    /** THE HOST'S OPTIONAL QUESTION: what is waiting that `app` sent as `account`. */
    sentAndWaiting(account: string, app: string): Promise<Waiting[]>;
}

// ---------------------------------------------------------------------
// THE DUMMY STORY (roles-ui-mock/mock/hooks2.js). The person is whoever is signed in: the story's "alice".

const NAMES: Record<string, string> = { "acme-treasury": "Acme Treasury", payroll: "Payroll", "www.acme": "www.acme", family: "Family", "book-club": "Book Club", "psibase-news": "psibase-news" };
const role = (account: string, level: Level, more: Partial<Role> = {}): Role => ({ account, authService: "auth-roles", level, public: false, owned: false, deeper: false, waiting: 0, ...more });
/** The roles of the person (any account that is not one of the story's roles), and of each role. */
const PERSON: Role[] = [role("acme-treasury", "approve", { deeper: true, waiting: 2 }), role("family", "propose"), role("book-club", "approve"), role("psibase-news", "view", { public: true })];
const OF_ROLE: Record<string, Role[]> = {
    "acme-treasury": [role("payroll", "approve", { via: "acme-treasury", owned: true }), role("www.acme", "approve", { via: "acme-treasury", owned: true })],
};
/** Each account's record, by the story: approvals needed, and who else can approve. An owned account is decided where its owner is. */
const RECORD: Record<string, { needed: number; others: string[]; level: Level }> = {
    "acme-treasury": { needed: 2, others: ["bob", "carol"], level: "approve" },
    payroll: { needed: 2, others: ["bob", "carol"], level: "approve" },
    "www.acme": { needed: 2, others: ["bob", "carol"], level: "approve" },
    family: { needed: 1, others: ["mom", "dad"], level: "propose" },
    "book-club": { needed: 1, others: ["erin", "frank"], level: "approve" },
    "psibase-news": { needed: 1, others: ["dan"], level: "view" },
};
const isRole = (account: string) => account in NAMES;
/** The accounts the story has taken the person out of (`onMembersChanged`, fired by the dummy's own hand below). */
const removedFrom = new Set<string>();
const hearers = new Set<(change: MembersChanged) => void>();
let nextProposal = 54;
const proposed: { id: number; account: string; app: string; needed: number; have: number }[] = [];

const ok = <T>(value: T): Promise<T> => Promise.resolve(structuredClone(value));

export const roles: RolesHooks = {
    nameOf: (account) => NAMES[account] ?? account,
    rolesOf: (who) => ok((isRole(who) ? (OF_ROLE[who] ?? []) : PERSON).filter((r) => !removedFrom.has(r.account))),
    waitingCount: (_person, account) => ok(PERSON.find((r) => r.account === account)?.waiting ?? 0),
    page: (account) => ok({ app: "account", path: `/?account=${encodeURIComponent(account)}` }),
    approvalsNeeded: (account) => ok(RECORD[account]?.needed ?? 1),
    sendOutcome: (account, _person) => {
        const record = RECORD[account] ?? { needed: 1, others: [], level: "none" as Level };
        if (removedFrom.has(account) || record.level === "view" || record.level === "none") return ok({ outcome: "refused" as const, approvalsNeededAfter: record.needed, canApprove: record.others });
        if (record.level === "propose") return ok({ outcome: "propose" as const, approvalsNeededAfter: record.needed, canApprove: record.others });
        if (record.needed > 1) return ok({ outcome: "propose-and-approve" as const, approvalsNeededAfter: record.needed - 1, canApprove: record.others });
        return ok({ outcome: "approve-and-send" as const, approvalsNeededAfter: 0, canApprove: record.others });
    },
    propose: (account, app, _reason, _lifetime) => {
        const record = RECORD[account] ?? { needed: 1, others: [], level: "none" as Level };
        const id = nextProposal++;
        proposed.push({ id, account, app, needed: record.needed, have: record.level === "approve" && record.needed > 1 ? 1 : 0 });
        return ok({ id });
    },
    approve: (id) => {
        const p = proposed.find((x) => x.id === id);
        if (p) p.have++;
        return ok({ complete: !p || p.have >= p.needed });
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
                .map((p) => ({ id: p.id, account: p.account, title: `Sent as ${NAMES[p.account] ?? p.account}`, progress: `${p.have} of ${p.needed} approved`, link: { app: "account", path: `/?account=${encodeURIComponent(p.account)}&proposal=${p.id}` } })),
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
