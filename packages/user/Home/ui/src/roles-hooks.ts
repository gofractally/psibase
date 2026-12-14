// THE ONE HOOKS MODULE OF ROLES. Everything Home knows of roles (shared accounts: who may use an account, at what
// level, what waits, what a send in a role becomes) it asks HERE and nowhere else, and this module asks THE CHAIN:
// the role registry and the accounts service, through the dock's own host. (roles-story.ts answers the same
// interface with a made-up story, for the unit tests.)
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
// THE CHAIN'S ANSWERS.

const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;
const LEVELS: ReadonlySet<string> = new Set(["none", "view", "propose", "approve"]);
/** A query service asked in GraphQL text through the dock's own host, as the signed-in account. Undefined: no answer. */
const asked = async (service: string, query: string): Promise<Record<string, unknown> | undefined> => {
    const reply = await fetch(`/proxy/${service}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, cache: "no-store" });
    if (!reply.ok) return undefined;
    const data = ((await reply.json()) as { data?: unknown }).data;
    return data && typeof data === "object" ? (data as Record<string, unknown>) : undefined;
};
/** One row of the registry's answer, read strictly: anything that is not the shape is no row. */
const roleOf = (row: unknown): Role | undefined => {
    const given = row as (Partial<Record<keyof Role, unknown>> & { auth_service?: unknown }) | null;
    // (A client plugin writes its field names in snake case; the query service's own are camel case. Either is read.)
    const r = given && { ...given, authService: given.authService ?? given.auth_service };
    if (!r || typeof r.account !== "string" || !ACCOUNT.test(r.account) || typeof r.authService !== "string" || !ACCOUNT.test(r.authService) || typeof r.level !== "string" || !LEVELS.has(r.level)) return undefined;
    const via = typeof r.via === "string" && ACCOUNT.test(r.via) ? r.via : undefined;
    return { account: r.account, authService: r.authService, level: r.level as Level, public: r.public === true, owned: r.owned === true, ...(via ? { via } : {}), deeper: r.deeper === true, waiting: typeof r.waiting === "number" && r.waiting > 0 ? Math.floor(r.waiting) : 0 };
};
/** The role registry's app: the one whose client plugin the dock asks which accounts an account may act as. */
export const REGISTRY_APP = "roles";
/** The dock's way of asking an app's client plugin as that app's view (carry.ts `ask`), given by main.ts once the supervisor's frame is there. */
let plugin: (app: string, method: string, args: object) => Promise<unknown> = () => Promise.reject(new Error("no supervisor yet"));
export const connectRoles = (ask: typeof plugin): void => void (plugin = ask);
/** NOT BUILT against the chain yet: said by name, so that nothing pretends. */
export const NOT_BUILT = "not built";

export const roles: RolesHooks = {
    // THE REGISTRY: the accounts `who` may act as. ASKED OF THE REGISTRY'S OWN CLIENT PLUGIN, as its view (the way the
    // dock reads the store): its query service answers a request passed on through another app's host as nobody, the
    // dock's included, so there is no reading it through `/proxy/`. It lists the roles of each role under it too
    // (`via`): the rows of `who` itself are the ones reached directly.
    rolesOf: async (who) => {
        if (!ACCOUNT.test(who)) return [];
        const said = await plugin(REGISTRY_APP, "roles_of", { who });
        const rows = Array.isArray(said) ? said : [];
        return rows.flatMap((row) => roleOf(row) ?? []).filter((role) => (role.via ?? who) === who);
    },
    waitingCount: async (person, role) => (await roles.rolesOf(person)).find((r) => r.account === role)?.waiting ?? 0,
    // (A display name is a profile's; until the dock reads profiles for roles, the account's own name.)
    nameOf: (account) => account,
    authServiceOf: async (account) => {
        if (!ACCOUNT.test(account)) return undefined;
        const named = ((await asked("accounts", `{ getAccount(accountName: "${account}") { authService } }`))?.getAccount as { authService?: unknown } | null | undefined)?.authService;
        return typeof named === "string" && ACCOUNT.test(named) ? named : undefined;
    },
    // NOT BUILT: the account service's event 6 is not subscribed to yet. The dock asks the registry again each time
    // a role is entered and each time the panel is opened; a removal between those is not heard.
    onMembersChanged: () => () => undefined,
    // NOT BUILT: the send path. Each refuses by name; the window says so and nothing is sent.
    wrap: () => Promise.reject(new Error(NOT_BUILT)),
    openPage: () => Promise.reject(new Error(NOT_BUILT)),
    pageTold: () => undefined,
    sign: () => Promise.reject(new Error(NOT_BUILT)),
    vaultHolds: () => Promise.resolve([]),
    workingOn: () => Promise.resolve(undefined),
    sentAndWaiting: () => Promise.resolve([]),
};
