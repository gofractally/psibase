// THE ONE HOOKS MODULE OF ROLES. Everything Home knows of roles (shared accounts: who may use an account, at what
// level, what waits, what a send in a role becomes) it asks HERE and nowhere else, and this module asks THE CHAIN:
// the role registry and the accounts app, each through its own client plugin (the dock's hooks: `connectRoles`,
// `connectAuths`), and the owners' service through the dock's own host (`asked`). (roles-story.ts answers
// the same interface with a made-up story, for the unit tests.)
//
// Every shape is a schema type: account names, enums, counts, times. No JSON text, no hex.
//
// NO APP IS NAMED IN HOME FOR THIS: an account's "Sign-in & security" page lives at the account's own auth service,
// whichever the accounts service says that is (`authServiceOf`). The names below are the dummy story's data.
import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { type Who, mayAskApps, throughHome } from "./asks";
import type { Watch } from "./hooks";
import { type RoleKey, type WorkingState, couldNotAsk, roleKeysOf, roleUse } from "./roles-core";
import { asked as firstOf } from "./watch";

/**
 * THE HEIGHT OF A LAYER'S FRAME from what its page says it wants (`wrap-height`): that, and never more than the screen
 * leaves under the window's title, strip and foot (the style sheet's own bound, roles.css). Undefined: not a height;
 * the frame keeps the room the style sheet gives it.
 */
export const layerHeight = (wanted: unknown): string | undefined =>
    typeof wanted === "number" && Number.isFinite(wanted) && wanted > 0 ? `min(${Math.min(Math.max(Math.ceil(wanted), 120), 4000)}px, calc(100vh - 230px))` : undefined;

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
    /** Proposals of the account that are approved and only wait to be sent (the registry's `ready`; 0 where it says none). */
    ready: number;
    /** ON THE LAST ROW ONLY: the registry's answer was cut off, and there are accounts it did not list. */
    more?: boolean;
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
    /**
     * Only on what an app asked to send in a role, as the dock read it (submit-read.ts): THE APP WHOSE PLUGIN ADDED
     * THIS ACTION, where that is another app than the one that sent. None: the sending app's own. The dock's own
     * note, for its sheet (roles-core.ts `mustApprove`, `approvalOf`): no plugin and no page is handed it.
     */
    added?: string;
}
/**
 * AN AUTH SERVICE'S OWN ASK PAGE for a send as one of its accounts: the service, and the page of it. The dock puts
 * it in its one window, as it puts any plugin's ask, AND HANDS IT THE WHOLE of what the account is to send: only an
 * account's own auth service is handed that (roles-core.ts `mayHandWhole`).
 */
export interface AskPage {
    service: string;
    path: string;
    /**
     * WHY ITS PLUGIN ASKS, where it said so (supervisor:roles `ask-page.reason`): what of the account's own keys it
     * could not read. The plugin's own words, as the supervisor's frame told them; the dock shows them over the page,
     * set apart as the service's (approvals.ts `layerBody`), and writes none of them. None: it gave none.
     */
    reason?: string;
}
/**
 * WHAT A LAYER'S AUTH SERVICE ANSWERS (auth-plugin-contract.wit `wrap-answer`), and it is one of three: THE ACTIONS
 * ITS PARENT on the stack must send (the unwinding goes on); A SET OF KEYS and how many of them it takes (it ends
 * here, if the vault holds enough of them: the transaction is signed and goes out); or NO, with its reason. A
 * person's passkey account is 1 of 1; nothing about the bottom of the stack is special. A KEY is the record the
 * plugin answered (roles-core.ts `RoleKey`): the hash of the code that checks it beside the key, never a name.
 */
export type Answer = { parentActions: Action[] } | { keys: RoleKey[]; needed: number } | { refused: string };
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
    /** `said`: none the first time; after the service's page was shown, what that page said (the plugin's own packed bytes), and `wrap` is asked again. */
    wrap(account: string, actions: Action[], parent: string | undefined, said?: string): Promise<Wrap>;
    /**
     * THE SERVICE'S PAGE IS OPENED in the frame the dock made for it, handed what it may see, and heard: the
     * person went on, with what the page said for its plugin, or said no. (Never called for a page that is not the
     * account's own auth service's: the dock's rule, not this module's.)
     */
    openPage(frame: HTMLIFrameElement, page: AskPage, handed: Handed): Promise<{ said: string } | { refused: string }>;
    /** The page is told that the vault cannot satisfy the keys it answered (`held` of them, of `needed`): IT says why, in its own words. Nothing was sent. */
    pageTold(frame: HTMLIFrameElement, short: { needed: number; held: number }): void;
    /** "Is `account` working on sending this action?", routed to its auth service. Undefined: it has no answer, and nothing is shown. */
    workingOn(account: string, action: Action): Promise<WorkingOn | undefined>;
    /** The same question, for the dock's own use after a send: the service's word. Undefined: IT COULD NOT BE ASKED. */
    workingState(account: string, action: Action): Promise<WorkingState | undefined>;
    /** An account's members changed (event 6). Returns the way to stop hearing. Subscribed, never polled. */
    onMembersChanged(heard: (change: MembersChanged) => void): () => void;
    // ---- Home's own (absent from the services by design) ----
    /** The account's name for people: its profile's, where it has one; else the account. */
    nameOf(account: string): string;
    /**
     * THE AUTH SERVICE OF AN ACCOUNT, as the accounts service has it. It is where the account's own "Sign-in &
     * security" page lives, and the one app the dock frames for the account in use without its being in anybody's
     * list (arrive.ts `mayFrame`). Resolves undefined: ANSWERED, and there is no such account or it names none.
     * REJECTS where it could not be asked (roles-core.ts `couldNotAsk`): nothing is concluded or kept from that.
     */
    authServiceOf(account: string): Promise<string | undefined>;
    /**
     * WHERE AN ACCOUNT STANDS, as the chain says it: whether there is such an account (`there`), and whether THE
     * PRODUCERS SPEAK FOR IT (`producers`): its account is owned, one owner above another, by an account of the
     * producers' own (`standingAsked`). What the dock frames of the network's own pages rests on this and on no name
     * (arrive.ts `isNetworksOwn`). REJECTS where any part of it could not be asked: nothing is concluded from that.
     */
    standingOf(account: string): Promise<Standing>;
    /**
     * THE STARTING GRID: of `names`, the ones the chain says ARE ACCOUNTS THE PRODUCERS SPEAK FOR (the `there` and
     * `producers` of `standingOf`, by the same rule), in the order given, each once. It is what is on the home screen
     * of an account that never added or removed an app: the same for every account of the network (grid.ts).
     * NAMES IN, NAMES OUT, AND THE ONE PLACE THAT READS IT: when the chain says by a field of its own which apps a
     * network starts an account with (gofractally/psibase#3466), that reading replaces the inside of this one
     * function and nothing else changes. REJECTS where any part of it could not be asked: nothing is concluded from
     * that, and no name is put in.
     */
    startingGrid(names: readonly string[]): Promise<string[]>;
    /**
     * THE VAULT SIGNS ONE TRANSACTION of the actions the relay ended at, with the keys that satisfy the set the
     * layer answered, and it goes out. `id`: the number the account in use's service gave what now waits there.
     */
    /** `answeredBy`: the layer whose auth service answered these actions (the one above the layer that signs); none where what the app sent is signed as it is. */
    sign(person: string, actions: Action[], keys: RoleKey[], answeredBy: string | undefined): Promise<{ id: number }>;
    /** THE VAULT: which of these keys it holds. */
    /** `account`: whose keys they are (the layer that answered them). */
    vaultHolds(keys: RoleKey[], account: string, person: string): Promise<RoleKey[]>;
    /** THE HOST'S OPTIONAL QUESTION: what is waiting that `app` sent as `account`. */
    sentAndWaiting(account: string, app: string): Promise<Waiting[]>;
}

/** Where an account stands (`RolesHooks.standingOf`). */
export type Standing = { there: boolean; producers: boolean };
/**
 * The auth service of the producers' own accounts: the chain lets no other account name it as its own (the service
 * refuses every account but those), so an account that has it IS the producers.
 */
export const PRODUCERS_AUTH = "producers";
/** The auth service of an account that one other account speaks for whole: its owner. */
export const OWNED_AUTH = "auth-delg";
/** The auth service of an account that several people approve for: a shared account. */
export const SHARED_AUTH = "auth-multi";
/** The page of an auth service where an account under it is made. */
export const NEW_ACCOUNT_PATH = "/new.html";
/**
 * THE ACCOUNT'S PANEL, ITS ROWS THAT MAKE AN ACCOUNT under an auth service: which service, and the page of it that
 * makes one. THE ONE PLACE where these services are named for it (`OWNED_AUTH`, `SHARED_AUTH`): a registry of the
 * auth services that can make an account, when the network has one, replaces both names and this list is read from
 * it. Whether a row's page is framed is the dock's rule as for any page (arrive.ts `mayFrame`): nothing here says so.
 */
export type MakeWay = { way: "make"; id: string; label: string; app: string; path: string };
export const makeAccountWays = (): MakeWay[] => [
    { way: "make", id: "me-make-owned", label: "＋ New account", app: OWNED_AUTH, path: NEW_ACCOUNT_PATH },
    { way: "make", id: "me-make-shared", label: "＋ New shared account", app: SHARED_AUTH, path: NEW_ACCOUNT_PATH },
];
/**
 * WHETHER A ROW OF THE DOCK'S OWN MENU OFFERS A PAGE OF `app`: read from the one list (`makeAccountWays`), and no
 * name is written a second time. It frames nothing by itself. What it changes is in the dock's rule: for such an app
 * the store's list does not count, and its page is framed where the chain says the producers speak for its account
 * (arrive.ts `isNetworksOwn`, `offered`), so that a row the dock offers opens its page and not the store's.
 */
export const menuOffers = (app: string): boolean => makeAccountWays().some((row) => row.app === app);
/**
 * THE ROWS THAT ARE DRAWN: a row that makes an account is in the account's panel ONLY WHERE THE DOCK WOULD FRAME THE
 * PAGE IT OFFERS, as things are known now (`framed`: main.ts `mayShow`, the dock's one rule for any page). A network
 * that has no such service, or one whose account the producers do not speak for, has no such row: drawn there, its
 * press ended at the dock's line that there is no such app. NOT KNOWN YET (the chain has not said where the service's
 * account stands, or could not be asked) IS NOT DRAWN EITHER: the row comes, in its place, when the answer is kept
 * (`makeWaysAsker`). Every row goes through this one test, in the list's order, and no name is written for it.
 */
export const makeWaysDrawn = (rows: MakeWay[], framed: (app: string) => boolean): MakeWay[] => rows.filter((row) => framed(row.app));
/** What the asking for those rows reads and does (main.ts gives it). `C`: where an account stands (`Standing`). */
export type MakeWaysDoings<C> = {
    /** The rows: the one list (`makeAccountWays`). */
    rows(): MakeWay[];
    /** Where the account of `app` stands, as kept NOW. Undefined: not asked yet, or it could not be asked. */
    standing(app: string): C | undefined;
    /** THE CHAIN IS ASKED where the account of `app` stands: ONE asking, no second try and no clock. Undefined: it could not be asked. */
    askChain(app: string): Promise<{ answer: C } | undefined>;
    keepChain(app: string, answer: C): void;
    /** An answer was kept: what waited for it is decided, and the panel is drawn with it (main.ts `settle`, `drawPanels`). */
    kept(): void;
};
/**
 * THE ASKING FOR THE ROWS THAT MAKE AN ACCOUNT, so that the account's panel opens whole. `run()`: the dock has started
 * as the account; and each time the account's panel is opened. EACH ROW'S SERVICE WITH NO ANSWER KEPT is asked about,
 * once a run and never while its asking is still on its way: so once for a load of the dock where the chain answers,
 * and again at a panel's opening only where there is still no answer. An answer is kept as a page's asking keeps it,
 * whatever it says ("there is no such account" is an answer). COULD NOT BE ASKED: nothing is kept and nothing
 * concluded; the row is not drawn, and the next opening asks again. Nothing here runs on a clock. `clear()`: another
 * account, or nobody: an answer that comes late is kept for nobody.
 */
export const makeWaysAsker = <C>(d: MakeWaysDoings<C>) => {
    /** The services an asking is on its way about. */
    const flying = new Set<string>();
    /** The load of the dock the askings are for: another after `clear`. */
    let load = 0;
    const ask = async (app: string, mine: number): Promise<void> => {
        let said: { answer: C } | undefined;
        try {
            said = await d.askChain(app);
        } catch {
            // (An asking that fails could not be asked.)
            said = undefined;
        }
        // (An answer for a load that is over is nobody's; what flies now is the new load's own.)
        if (mine !== load) return;
        flying.delete(app);
        if (!said) return;
        d.keepChain(app, said.answer);
        d.kept();
    };
    return {
        run: (): Promise<void> => {
            const mine = load;
            const now = [...new Set(d.rows().map((row) => row.app))].filter((app) => d.standing(app) === undefined && !flying.has(app));
            for (const app of now) flying.add(app);
            return Promise.all(now.map((app) => ask(app, mine))).then(() => undefined);
        },
        clear: (): void => {
            flying.clear();
            load++;
        },
    };
};
/** The most owners that are followed upward from an account (an app, the network's root, the producers). */
export const MAX_OWNERS = 4;
/**
 * WHERE AN ACCOUNT STANDS, from two questions (made apart from who answers them, so that it is tested without a
 * node). `authOf(account)`: its auth service, undefined where there is no such account. `ownerOf(account)`: for an
 * account its owner speaks for, that owner and the owner's auth service; undefined where it names none.
 * THE PRODUCERS SPEAK FOR IT when, going from the account to its owner at most `MAX_OWNERS` times, an account of the
 * producers' own is reached, EVERY ACCOUNT ON THE WAY being one its owner speaks for whole (`OWNED_AUTH`): an
 * account with a key or members of its own on the way ends it, and the answer is no.
 */
export const standingAsked = async (account: string, authOf: (account: string) => Promise<string | undefined>, ownerOf: (account: string) => Promise<{ owner: string; auth: string } | undefined>): Promise<Standing> => {
    let auth = await authOf(account);
    if (auth === undefined) return { there: false, producers: false };
    let at = account;
    for (let owners = 0; ; ++owners) {
        if (auth === PRODUCERS_AUTH) return { there: true, producers: true };
        if (auth !== OWNED_AUTH || owners >= MAX_OWNERS) return { there: true, producers: false };
        const above = await ownerOf(at);
        if (!above) return { there: true, producers: false };
        at = above.owner;
        auth = above.auth;
    }
};
/**
 * THE STARTING GRID (`RolesHooks.startingGrid`), from two questions that each take MANY ACCOUNTS AT ONCE (made apart
 * from who answers them, so that it is tested without a node). `authsOf(accounts)`: each account's auth service; an
 * account that is not in the answer is no account. `ownersOf(accounts)`: for each account its owner speaks for, that
 * owner and the owner's auth service; one that is not in the answer names none.
 * THE RULE IS `standingAsked`'s, account by account (the two are held to the same cases): a name is in where the
 * producers speak for it. WHAT IT ASKS: once for all the names, and once more for each owner above them, at most
 * `MAX_OWNERS` times: a number fixed by the list of names, whatever the number of accounts on the chain.
 */
export const startingAsked = async (
    names: readonly string[],
    authsOf: (accounts: readonly string[]) => Promise<ReadonlyMap<string, string>>,
    ownersOf: (accounts: readonly string[]) => Promise<ReadonlyMap<string, { owner: string; auth: string }>>,
): Promise<string[]> => {
    const asked = [...new Set(names)];
    if (!asked.length) return [];
    const auths = await authsOf(asked);
    /** Each name that is still on its way up: the account reached, and that account's auth service. */
    let climbing = asked.flatMap((name) => {
        const auth = auths.get(name);
        return auth === undefined ? [] : [{ name, at: name, auth }];
    });
    const own = new Set<string>();
    for (let owners = 0; ; ++owners) {
        for (const one of climbing) if (one.auth === PRODUCERS_AUTH) own.add(one.name);
        climbing = climbing.filter((one) => one.auth === OWNED_AUTH);
        if (!climbing.length || owners >= MAX_OWNERS) break;
        const above = await ownersOf([...new Set(climbing.map((one) => one.at))]);
        climbing = climbing.flatMap((one) => {
            const up = above.get(one.at);
            return up ? [{ name: one.name, at: up.owner, auth: up.auth }] : [];
        });
    }
    return asked.filter((name) => own.has(name));
};

// ---------------------------------------------------------------------
// THE CHAIN'S ANSWERS.

/**
 * NAMES, BY THE TREE'S SHARED RULES (packages/shared-ui/lib/account-form.ts: no pattern is written beside them).
 * AN ACCOUNT (a person, a role, the account a role is reached through) is `accountNamePattern`: a name may begin with
 * a digit. A SERVICE (an account's auth service; the one that answered `working-on`) is held to an app's name
 * (`appNamePattern`: the same, and a letter first): the dock asks its plugin and frames its page at its own address.
 */
const ACCOUNT = accountNamePattern;
const SERVICE = appNamePattern;
/**
 * An account's text as an owner may have it: a name, or a name with a sub-account's number after a `+` (a service's
 * further accounts: `name+1` to `name+255`), as the tree's codec reads the two (packages/shared-ui/lib/account-codec.ts
 * `accountNumberFromString`). The text of a number (`#...`) is no name, and is put into no question.
 */
const isOwnedName = (text: string): boolean => !text.startsWith("#") && accountNumberFromString(text) !== 0n;
const LEVELS: ReadonlySet<string> = new Set(["none", "view", "propose", "approve"]);
/**
 * How long the node is given to answer ONE request of the dock's about the chain (main.ts `CANONICAL_ASK_MS`: the
 * same figure, in the same form, a time handed to the request itself). A question of several requests (`standingOf`:
 * an account, then its owners) gives each its own: a node that answers slowly over a chain of owners is still
 * answered, and one that takes a request and never answers ends that request, and so the question.
 */
export const CHAIN_ASK_MS = 10_000;
/**
 * THE OWNERS' SERVICE (`OWNED_AUTH`) asked in GraphQL text through the dock's own host, FOR the signed-in account
 * (asks.ts: there is no address to ask at for a visitor, or before it is known who is there). IT IS THE ONE QUESTION
 * OF THIS MODULE THAT THE PAGE STILL SENDS ITSELF, and it is of that one service: no other service's name can be
 * put into it. Resolves ONLY WITH AN ANSWER. Where it could not be asked (nobody known to ask for; the node refused
 * or said nothing readable) it REJECTS (roles-core.ts `couldNotAsk`): that is never "asked, and there is none". A
 * NODE THAT TOOK THE REQUEST AND DID NOT ANSWER IN TIME (`CHAIN_ASK_MS`) could not be asked either: the request is
 * ended, and this fails with the request's own failure, as it does where the connection was refused. No request
 * waits without an end, and nothing is looked at again by a clock meanwhile.
 */
const asked = async (query: string): Promise<Record<string, unknown>> => {
    const at = throughHome(person(), OWNED_AUTH, "/graphql");
    if (!at) throw couldNotAsk("who is signed in is not known");
    const reply = await fetch(at, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, cache: "no-store", signal: AbortSignal.timeout(CHAIN_ASK_MS) });
    if (!reply.ok) throw couldNotAsk(`${OWNED_AUTH} answered ${reply.status}`);
    const data = ((await reply.json()) as { data?: unknown }).data;
    if (!data || typeof data !== "object") throw couldNotAsk(`${OWNED_AUTH} gave no answer`);
    return data as Record<string, unknown>;
};
/** One row of the registry's answer, read strictly: anything that is not the shape is no row. */
const roleOf = (row: unknown): Role | undefined => {
    const given = row as (Partial<Record<keyof Role, unknown>> & { auth_service?: unknown }) | null;
    // (A client plugin writes its field names in snake case; the query service's own are camel case. Either is read.)
    const r = given && { ...given, authService: given.authService ?? given.auth_service };
    if (!r || typeof r.account !== "string" || !ACCOUNT.test(r.account) || typeof r.authService !== "string" || !SERVICE.test(r.authService) || typeof r.level !== "string" || !LEVELS.has(r.level)) return undefined;
    const via = typeof r.via === "string" && ACCOUNT.test(r.via) ? r.via : undefined;
    return { account: r.account, authService: r.authService, level: r.level as Level, public: r.public === true, owned: r.owned === true, ...(via ? { via } : {}), deeper: r.deeper === true, waiting: typeof r.waiting === "number" && r.waiting > 0 ? Math.floor(r.waiting) : 0, ready: typeof (r as { ready?: unknown }).ready === "number" && ((r as { ready: number }).ready) > 0 ? Math.floor((r as { ready: number }).ready) : 0 };
};
/**
 * THE REGISTRY'S ANSWER, READ: the rows of `who` itself. ONLY A LIST IS AN ANSWER: anything else is "could not ask",
 * never "asked, and there are none". It lists the roles of each role under `who` too (`via`): the rows of `who` itself
 * are the ones reached directly. CUT OFF: the registry says so on its LAST row, whichever account that row is of; it
 * is kept as the last word of the rows listed here, and on no other row.
 */
export const rolesAnswered = (said: unknown, who: string): Role[] => {
    if (!Array.isArray(said)) throw couldNotAsk("the registry answered no list");
    const cut = (said[said.length - 1] as { more?: unknown } | null | undefined)?.more === true;
    const mine = said.flatMap((row) => roleOf(row) ?? []).filter((role) => (role.via ?? who) === who);
    if (cut && mine.length) mine[mine.length - 1] = { ...mine[mine.length - 1], more: true };
    return mine;
};
/** The registry's rows of an account, watched (hooks.ts `rolesOf`), given by main.ts: the one hooks module of the dock's answers it. */
let registry: (who: string) => Watch<Role[]> = () => (onItem) => (onItem({ pending: false, followed: false, error: { reason: "no supervisor yet", retry: () => undefined } }), () => undefined);
/** Who the dock is open as, as the network has answered (main.ts gives it: arrive.ts `knownWho`). */
let person: () => Who = () => undefined;
export const connectRoles = (rolesOf: typeof registry, who: () => Who): void => {
    registry = rolesOf;
    person = who;
};
/** Whom each of some accounts has its signing done by, watched (hooks.ts `authServices`), given by main.ts: the one hooks module of the dock's answers it. */
let auths: (accounts: readonly string[]) => Watch<readonly (string | null)[]> = () => (onItem) => (onItem({ pending: false, followed: false, error: { reason: "no supervisor yet", retry: () => undefined } }), () => undefined);
export const connectAuths = (authServices: typeof auths): void => void (auths = authServices);
/**
 * THE AUTH SERVICE OF EACH OF `accounts`, ASKED OF THE ACCOUNTS APP'S OWN CLIENT PLUGIN, as its view (the way the dock
 * reads the registry: hooks-live.ts `authServices`), FOR the signed-in account: for a visitor, and before it is known
 * who is there, nothing is asked. THE PAGE SENDS NO REQUEST FOR IT: the plugin asks the chain, once for all the
 * names, when its query is opened. The answer as it is at the moment it is asked for: the first the watch hands.
 * Resolves ONLY WITH AN ANSWER, one entry for each name in the order given; null: no account has the name. HOWEVER
 * IT FAILS (no supervisor yet, the dock may not ask, the plugin's failure or the field's, what was asked for changed
 * under it, a list that is not one entry a name) IT COULD NOT BE ASKED (roles-core.ts `couldNotAsk`, with the words
 * it came with): that is never "asked, and there is none".
 * THE TIME IS THE REQUEST'S OWN (`CHAIN_ASK_MS`, handed to the first answer): one opened query is one request of the
 * node by the plugin's host, and that request has no end of its own. Not answered in time: the query is let go of,
 * and it could not be asked. Nothing asks again by itself.
 */
const authsAsked = async (accounts: readonly string[]): Promise<readonly (string | null)[]> => {
    if (!mayAskApps(person())) throw couldNotAsk("who is signed in is not known");
    const said = await firstOf(auths(accounts), AbortSignal.timeout(CHAIN_ASK_MS)).catch((why: unknown) => Promise.reject(couldNotAsk(String((why as Error | null)?.message ?? why))));
    if (said.length !== accounts.length) throw couldNotAsk("accounts gave no answer");
    return said;
};
/** The dock's two requests of the supervisor's frame for a send in a role (carry.ts `roles`), given by main.ts. */
let request: (action: "roles-wrap" | "roles-send" | "roles-use" | "roles-render" | "roles-working", payload: object) => Promise<unknown> = () => Promise.reject(new Error("no supervisor yet"));
export const connectRolesSend = (ask: typeof request): void => void (request = ask);
/**
 * THE SUPERVISOR'S FRAME IS TOLD WHICH ROLE IS IN USE (Supervisor host/acting.ts), or that none is: from then on the
 * plugin of an app the dock shows is told the role account. `stack`: the accounts entered, in order. THE FRAME reads
 * from the chain which service is each rung's own and asks each the level NOW; it refuses a stack it does not
 * confirm (rejects with its words). Resolves with the services that are a rung's own (the person's included): those
 * act for the person; every other app's sends are unwound.
 */
export const tellRole = async (stack: readonly string[], atLeast?: number): Promise<string[]> => {
    // (`atLeast`: asked BECAUSE OF AN EVENT of that block: the frame reads each level at it or after, roles-core.ts `roleUse`.)
    const said = (await request("roles-use", roleUse(stack, atLeast))) as { auth?: unknown } | null;
    return Array.isArray(said?.auth) ? said.auth.filter((s): s is string => typeof s === "string") : [];
};
/** An action as it crosses to the supervisor's frame: its argument is the hex its service's plugin answered, never read here. */
const wire = (a: Action) => ({ sender: a.sender, service: a.service, method: a.method, data: typeof a.data === "string" ? a.data : "" });
/** How each layer page that is up is told something. */
const pages = new WeakMap<HTMLIFrameElement, (message: object) => void>();
/** NOT BUILT against the chain yet: said by name, so that nothing pretends. */
export const NOT_BUILT = "not built";

/** How long the dock waits for an auth service's `working-on` after a send: the app's call is not held longer for it. */
export const WORKING_WAIT_MS = 5000;
const STATES: ReadonlySet<string> = new Set(["none", "deciding", "sent", "declined"]);
/**
 * `working-on` OF THE AUTH PLUGIN OF `account`, asked through the supervisor's frame as `wrap` is (`roles-working`;
 * which plugin is the host's to say, from the chain). Undefined: it could not be asked (a frame that does not know
 * the request, a plugin without the hook, no answer in time), which is never "it keeps nothing waiting".
 */
const working = async (account: string, action: Action): Promise<{ service: string; state: WorkingState; headline: string; link: string | undefined } | undefined> => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<undefined>((resolve) => (timer = setTimeout(() => resolve(undefined), WORKING_WAIT_MS)));
    const said = (await Promise.race([request("roles-working", { account, actions: [wire(action)] }).catch(() => undefined), late])) as { service?: unknown; state?: unknown; headline?: unknown; link?: unknown } | null | undefined;
    clearTimeout(timer);
    if (!said || typeof said.service !== "string" || !SERVICE.test(said.service) || typeof said.state !== "string" || !STATES.has(said.state)) return undefined;
    return { service: said.service, state: said.state as WorkingState, headline: typeof said.headline === "string" ? said.headline.slice(0, 160) : "", link: typeof said.link === "string" && said.link.startsWith("/") && !said.link.startsWith("//") ? said.link : undefined };
};

export const roles: RolesHooks = {
    // THE REGISTRY: the accounts `who` may act as. ASKED OF THE REGISTRY'S OWN CLIENT PLUGIN, as its view (the way the
    // dock reads the store; hooks-live.ts `rolesOf`): its query service answers a request passed on through another
    // app's host as nobody, the dock's included, so there is no reading it through `/proxy/`. The answer as it is at
    // the moment it is asked for: the first the watch hands (`rolesAnswered` is how it is read).
    rolesOf: async (who) => (ACCOUNT.test(who) ? firstOf(registry(who)) : []),
    waitingCount: async (person, role) => (await roles.rolesOf(person)).find((r) => r.account === role)?.waiting ?? 0,
    // (A display name is a profile's; until the dock reads profiles for roles, the account's own name.)
    nameOf: (account) => account,
    // WHOM THE ACCOUNT'S SIGNING IS DONE BY, of the accounts app's own client plugin (`authsAsked`). What is no
    // account's name is asked of nobody; the service answered is held to an app's name.
    authServiceOf: async (account) => {
        if (!ACCOUNT.test(account)) return undefined;
        const [named] = await authsAsked([account]);
        return typeof named === "string" && SERVICE.test(named) ? named : undefined;
    },
    standingOf: (account) =>
        standingAsked(account, roles.authServiceOf, async (of) => {
            // (An account's name as the chain writes one, an owner's included: nothing else is put into a question.)
            if (!isOwnedName(of)) return undefined;
            const said = await asked(`{ owner(account: "${of}") { owner } ownerAuth(account: "${of}") }`);
            const owner = (said.owner as { owner?: unknown } | null | undefined)?.owner;
            const auth = said.ownerAuth;
            return typeof owner === "string" && isOwnedName(owner) && typeof auth === "string" && SERVICE.test(auth) ? { owner, auth } : undefined;
        }),
    // THE SAME TWO QUESTIONS AS `standingOf`, EACH PUT ONCE FOR EVERY ACCOUNT IT IS ABOUT (one live query of the
    // accounts app's plugin for all the names, `authsAsked`; one request of the owners' service for each owner above
    // them, every part under a name of its own in the one request). A NAME, AND AN OWNER THE CHAIN ANSWERS, IS HELD
    // TO THE SAME FORM as there: nothing else is put into a question. (An auth service's name is put into none: it
    // is only compared with the two the rule knows.)
    startingGrid: (names) =>
        startingAsked(
            names.filter((name) => ACCOUNT.test(name)),
            async (accounts) => {
                const said = await authsAsked(accounts);
                const found = new Map<string, string>();
                accounts.forEach((account, i) => {
                    const named = said[i];
                    if (typeof named === "string") found.set(account, named);
                });
                return found;
            },
            // (Every account asked about here is a name that was held to an account's form above, or an owner that
            // was held to an owner's below.)
            async (accounts) => {
                const owners = new Map<string, { owner: string; auth: string }>();
                const said = await asked(`{ ${accounts.map((account, i) => `o${i}: owner(account: "${account}") { owner } a${i}: ownerAuth(account: "${account}")`).join(" ")} }`);
                accounts.forEach((account, i) => {
                    const owner = (said[`o${i}`] as { owner?: unknown } | null | undefined)?.owner;
                    const auth = said[`a${i}`];
                    if (typeof owner === "string" && isOwnedName(owner) && typeof auth === "string") owners.set(account, { owner, auth });
                });
                return owners;
            },
        ),
    // NOT BUILT: the account service's event 6 is not subscribed to yet. The dock asks the registry again each time
    // a role is entered and each time the panel is opened; a removal between those is not heard.
    onMembersChanged: () => () => undefined,
    // THE SEND PATH, through the supervisor's frame (carry.ts `roles`; Supervisor host/roles-wire.ts). WHICH PLUGIN IS
    // ASKED IS THE HOST'S TO SAY, from the chain: this names the account only.
    wrap: async (account, actions, parent, said) => {
        const got = (await request("roles-wrap", { account, ...(parent ? { parent } : {}), actions: actions.map(wire), ...(said === undefined ? {} : { said }) })) as { service?: unknown; answer?: Record<string, unknown> } | undefined;
        const answer = got?.answer;
        if (!got || typeof got.service !== "string" || !answer) throw new Error("no answer");
        // (WHY IT ASKS goes with its page, where its plugin said so: text, and not empty. Anything else is no reason.)
        if (answer.kind === "ask" && typeof answer.path === "string") return { page: { service: got.service, path: answer.path, ...(typeof answer.reason === "string" && answer.reason ? { reason: answer.reason } : {}) } };
        if (answer.kind === "parent-actions" && Array.isArray(answer.actions)) return { answer: { parentActions: (answer.actions as Action[]).map((a) => ({ sender: "", service: a.service, method: a.method, data: a.data })) } };
        // (A set of keys is carried as the records it came as, the hash of each key's checker beside the key. One that
        // cannot be read as that is no set of keys, and is refused as any answer that cannot be read: below.)
        const keys = answer.kind === "keys" && typeof answer.needed === "number" ? roleKeysOf(answer.keys) : undefined;
        if (keys) return { answer: { keys, needed: answer.needed as number } };
        return { answer: { refused: typeof answer.reason === "string" ? answer.reason : "" } };
    },
    // THE SERVICE'S OWN PAGE, at its own address, in the frame the dock made. It is told the whole when it says it
    // is ready, and heard: what it said for its plugin, or no. (Messages as in the contract's calling note.)
    openPage: (frame, page, handed) =>
        new Promise((resolve) => {
            const origin = `${location.protocol}//${page.service}.${location.host.split(".").slice(1).join(".")}`;
            const tell = (message: object) => frame.contentWindow?.postMessage({ dock: 1, ...message }, origin);
            pages.set(frame, tell);
            const heard = (event: MessageEvent) => {
                if (!frame.isConnected) return window.removeEventListener("message", heard);
                const m = event.data as { dock?: unknown; type?: unknown; id?: unknown; said?: unknown; reason?: unknown; action?: { service?: unknown; method?: unknown } } | null;
                if (event.source !== frame.contentWindow || event.origin !== origin || !m || m.dock !== 1) return;
                if (m.type === "wrap-ready") tell({ type: "wrap-whole", account: handed.account, ...(handed.parent ? { parent: handed.parent } : {}), actions: handed.whole.map((a) => ({ sender: a.sender, service: a.service, method: a.method, rawData: a.data })) });
                // AN ACTION IS DESCRIBED BY THE PLUGIN OF THE SERVICE THAT OWNS IT (its `render`), asked through the
                // supervisor's frame; where that service has no line for it, the plain line. The page that asks is the
                // layer's own, and is told only of actions it was handed.
                else if (m.type === "render-action" && typeof m.id === "number") {
                    const id = m.id;
                    const asked = m.action as { service?: unknown; method?: unknown; rawData?: unknown } | undefined;
                    const mine = handed.whole.find((a) => a.service === asked?.service && a.method === asked?.method && a.data === asked?.rawData);
                    const plain = { headline: `${String(asked?.service ?? "").slice(0, 24)}: ${String(asked?.method ?? "").slice(0, 32)}`, detail: null };
                    void (mine ? request("roles-render", { account: handed.account, actions: [wire(mine)] }) : Promise.resolve(null)).then(
                        (said) => {
                            const line = said as { headline?: unknown; detail?: unknown } | null;
                            tell({ type: "rendered", id, ...(line && typeof line.headline === "string" && line.headline ? { headline: line.headline.slice(0, 160), detail: typeof line.detail === "string" ? line.detail : null } : plain) });
                        },
                        () => tell({ type: "rendered", id, ...plain }),
                    );
                }
                // (OPTIONAL: the page says how tall it wants to be; the window grows to that, up to what the screen
                // leaves under its title, strip and foot. A page that says nothing gets all of that room.)
                else if (m.type === "wrap-height") frame.style.height = layerHeight((m as { height?: unknown }).height) ?? "";
                else if (m.type === "wrap-said" && typeof m.said === "string" && /^(?:[0-9a-f]{2})*$/.test(m.said) && m.said.length <= 2 * 64 * 1024) {
                    window.removeEventListener("message", heard);
                    resolve({ said: m.said });
                } else if (m.type === "wrap-refused") {
                    window.removeEventListener("message", heard);
                    resolve({ refused: typeof m.reason === "string" ? m.reason.replace(/\s+/g, " ").trim().slice(0, 200) : "" });
                }
            };
            window.addEventListener("message", heard);
            frame.src = `${origin}${page.path}`;
        }),
    pageTold: (frame, short) => pages.get(frame)?.({ type: "wrap-short", held: short.held, needed: short.needed }),
    // WHAT THE BOTTOM LAYER SIGNS IS SENT, as the signed-in person, by the supervisor's frame.
    sign: async (_person, actions, _keys, answeredBy) => {
        if (!answeredBy) throw new Error(NOT_BUILT);
        await request("roles-send", { account: answeredBy, actions: actions.map(wire) });
        return { id: 0 };
    },
    // NOT BUILT: the vault cannot be asked which keys it holds. The person's own keys are taken to be on this device
    // (if they are not, the signing fails and nothing is sent); any other account's are taken not to be.
    vaultHolds: (keys, account, person) => Promise.resolve(account === person ? keys.slice(0, 1) : []),
    // AN ACCOUNT SERVICE'S PAGE ASKS (main.ts `working-on`): the service's own line and where it shows it. A service
    // that keeps nothing waiting, or could not be asked: no answer, and the page shows nothing.
    workingOn: async (account, action) => {
        const said = await working(account, action);
        if (!said || said.state === "none") return undefined;
        return { state: said.state === "deciding" ? "waiting" : said.state === "sent" ? "sent" : "closed", line: said.headline, link: { app: said.service, path: said.link ?? "/" } };
    },
    workingState: async (account, action) => (await working(account, action))?.state,
    sentAndWaiting: () => Promise.resolve([]),
};
