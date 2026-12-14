// ROLES IN THE DOCK: the rules, as plain functions (main.ts draws and acts by them; roles-hooks.ts answers what is
// so on the chain). The owner's spec: agents/board/pages/social-roles-spec.md, sections 2, 5 and 6.
//
// A SESSION is the person who is signed in and the roles they entered, outermost first: alice, acme-treasury,
// payroll. The account in use is the last of them. The level at any depth is the LOWEST level along the path.
//
// WHAT AN APP IS TOLD is the account in use and the level, and NEVER THE PERSON (`appSession`): an app presents the
// same interface whichever member is browsing.
import type { Action, Level, Outcome, Rendered, SendOutcome } from "./roles-hooks";

/** One role entered: the account, its name for people, and the level the step into it gave. */
export interface Entered {
    account: string;
    name: string;
    level: Level;
    /** Owned outright by this account (the one it was reached through): a send as it is decided THERE. */
    ownedBy?: string;
}
/** The roles entered, outermost first. Empty: the person acts as themselves. */
export type RolePath = readonly Entered[];

const RANK: Record<Level, number> = { none: 0, view: 1, propose: 2, approve: 3 };
export const LEVEL_NAME: Record<Exclude<Level, "none">, string> = { view: "View", propose: "Propose", approve: "Approve" };

/** The level at the end of a path: the lowest along it. With no role entered a person approves for themselves. */
export const levelOf = (path: RolePath): Level => path.reduce<Level>((low, step) => (RANK[step.level] < RANK[low] ? step.level : low), "approve");

/** The account in use: the deepest role, or the person. */
export const inUse = (person: string, path: RolePath): string => (path.length ? path[path.length - 1].account : person);

/** One role deeper. A step that gives no level is not taken; nor one into an account already on the path (a cycle). */
export const entered = (person: string, path: RolePath, role: Entered): RolePath => (role.level === "none" || role.account === person || path.length >= MAX_PATH || path.some((step) => step.account === role.account) ? path : [...path, role]);

/** Back to a point on the path: the person (every role is left) or a role entered (those under it are left). Any other account: nothing changes. */
export const returnedTo = (person: string, path: RolePath, account: string): RolePath => {
    if (account === person) return [];
    const at = path.findIndex((step) => step.account === account);
    return at < 0 ? path : path.slice(0, at + 1);
};

/**
 * A MEMBER CHANGE REMOVED SOMEBODY (the account service's event): the path as it is afterwards. The person taken out
 * of a role they entered directly leaves it and everything under it; a role taken out of a deeper account (the
 * account one step up was removed from it) leaves from there. Anything else: unchanged.
 */
export const afterRemoval = (person: string, path: RolePath, change: { account: string; removed: readonly string[] }): RolePath => {
    const at = path.findIndex((step) => step.account === change.account);
    if (at < 0) return path;
    const through = at === 0 ? person : path[at - 1].account;
    return change.removed.includes(through) ? path.slice(0, at) : path;
};

/**
 * WHAT A FRAMED APP IS TOLD: the account in use and the level. Never the person, never the path. With no role
 * entered the account is the person's own and no level is said (the word is as it always was).
 */
export const appSession = (person: string | null, path: RolePath): { account: string | null; level?: Exclude<Level, "none"> } => {
    if (!person || !path.length) return { account: person };
    const level = levelOf(path);
    return { account: inUse(person, path), ...(level === "none" ? {} : { level }) };
};

/** "alice, for Acme Treasury, for Payroll": the full path, as the approval window names it. */
export const pathWords = (person: string, path: RolePath): string => [person, ...path.map((step) => `for ${step.name}`)].join(", ");

/** How many crumbs the bar shows whole; beyond it the middle ones collapse to one "…". */
export const MAX_CRUMBS = 3;
export type Crumb = { account: string; label: string; person: boolean; last: boolean } | { gap: true };

/**
 * THE BAR'S ACCOUNT BUTTON IN A ROLE (spec section 5, option A wide, C's compact form narrow, both with the level's
 * chip). Wide: the path, each crumb a step back (the person: leave every role); more than MAX_CRUMBS accounts and
 * the middle collapses. Narrow: the deepest name and the depth; the full path is the first thing in the menu.
 * NO ROLE: undefined, and the button is the account's own. A ROLE IS NEVER ENTERED WITHOUT THIS.
 */
export const barOf = (person: string, path: RolePath): { crumbs: Crumb[]; deepest: string; depth: number; level: Level; chip: string; label: string } | undefined => {
    if (!path.length) return undefined;
    const all: Crumb[] = [{ account: person, label: person, person: true, last: false }, ...path.map((step, i) => ({ account: step.account, label: step.name, person: false, last: i === path.length - 1 }))];
    const crumbs: Crumb[] = all.length > MAX_CRUMBS ? [all[0], { gap: true }, ...all.slice(all.length - (MAX_CRUMBS - 1))] : all;
    const level = levelOf(path);
    const chip = level === "none" ? "" : LEVEL_NAME[level];
    const deepest = path[path.length - 1].name;
    return { crumbs, deepest, depth: path.length, level, chip, label: `You are acting as ${deepest} (${pathWords(person, path)}). Level: ${chip}. Open to return to ${person}.` };
};

/** The words of one row of the Roles section. */
export const roleRowWords = (role: { name: string; level: Level; public: boolean; owned: boolean; via?: string }, viaName: string, waiting: number): { name: string; small: string; level: string; waits: string } => ({
    name: role.name,
    small: role.owned && role.via ? `Owned by ${viaName}` : role.public ? "Public" : "Lists you",
    level: role.level === "none" ? "" : LEVEL_NAME[role.level],
    waits: waiting > 0 ? `${waiting} waiting` : "",
});

/** Who pays, said in the menu while in a role. */
export const billedWords = (person: string): string => `Network use is charged to @${person}.`;

/** How deep a path of roles goes. One deeper is not entered, and a send along a longer one is refused in words. */
export const MAX_PATH = 5;

/** The same actions: as many, and each the same service, method and argument (the argument is never read: the same one, or not). */
export const sameActions = (a: readonly Action[], b: readonly Action[]): boolean => a.length === b.length && a.every((x, i) => x.service === b[i].service && x.method === b[i].method && Object.is(x.data, b[i].data));

/**
 * THE RELAY OF A SEND IN A ROLE (spec, "The two functions every auth service's plugin provides"). The path is walked
 * OUTERMOST FIRST: the account in use's auth plugin is asked to `wrap` what the app sends, the account it was
 * reached through to wrap THAT, and so on; each answer is what the next account down must send, so the dock writes
 * that account as its sender and nothing else. Last, the person's own service is asked, AND MUST ANSWER THE ACTIONS
 * UNCHANGED: the person can sign them, in one transaction. Undefined: it did not (the person cannot simply sign),
 * or the path is deeper than MAX_PATH; nothing is sent. THE DOCK UNDERSTANDS NONE OF THE ACTIONS.
 */
export const relayed = async (person: string, path: RolePath, actions: Action[], wrap: (account: string, actions: Action[]) => Promise<Action[]>): Promise<Action[] | undefined> => {
    if (path.length > MAX_PATH) return undefined;
    let now = actions;
    for (let at = path.length - 1; at >= 0; at--) {
        const next = at ? path[at - 1].account : person;
        now = (await wrap(path[at].account, now)).map((action) => ({ ...action, sender: next }));
    }
    return sameActions(await wrap(person, now), now) ? now : undefined;
};

/**
 * THE APPROVAL WINDOW IN A ROLE (spec section 6, and its nested section). What the person signs is described BY THE
 * PLUGINS, NESTED (`render`): the service of the account they sit in describes its action and has the owner of the
 * action inside describe that, and so on down to the target app's own description. THE LAYERS MAY BE DIFFERENT
 * SERVICES and none sees the whole, so THE PLAN IS ONE LINE PER LAYER, EACH SENTENCE ITS OWN SERVICE'S: the dock
 * adds only the number and the names of the path, and never a count of approvals of its own. The innermost, the
 * target app's, stays that app's own page.
 */
export interface PlanLine {
    /** 1 is the person's own step; the last is the account the action is sent as. */
    number: number;
    /** "alice, in Acme Treasury": who acts at this layer, and in which account. The dock's own words, from the path. */
    who: string;
    account: string;
    /** The service that wrote the sentence. */
    authService: string;
    /** That service's sentence, as it said it. */
    sentence: string;
}
/** The plan, read off the nested description: one line for each layer of the path, outermost description first (the person's own step). */
export const planOf = (person: string, path: RolePath, rendered: readonly Rendered[], nameOf: (account: string) => string): PlanLine[] => {
    const plan: PlanLine[] = [];
    const walk = (all: readonly Rendered[], depth: number): void => {
        if (depth >= path.length) return;
        for (const one of all) {
            plan.push({ number: plan.length + 1, who: `${depth ? nameOf(path[depth - 1].account) : person}, in ${nameOf(path[depth].account)}`, account: path[depth].account, authService: one.service, sentence: one.sentence });
            walk(one.inner, depth + 1);
        }
    };
    walk(rendered, 0);
    return plan;
};
export interface RoleAsk {
    outcome: Outcome;
    title: string;
    plan: PlanLine[];
    /** The press that goes on; none where the send is refused (only Close). */
    press: string | undefined;
    /** The person's one transaction, and the account's own send that follows it at once, said as two steps under the press. */
    twoStep: [string, string] | undefined;
    /** What the app's call is answered with when the person goes on. */
    answer: "refused" | "proposed" | "sent";
}
/**
 * `rendered`: the plugins' description of what the person is to sign (undefined: the relay ended in nothing they
 * can sign). `send`: what the service of the account the person sits in says the send becomes for them, which
 * names the press.
 */
export const roleAsk = (person: string, path: RolePath, rendered: readonly Rendered[] | undefined, send: Pick<SendOutcome, "outcome">, nameOf: (account: string) => string): RoleAsk => {
    const sentAs = path.length ? nameOf(path[path.length - 1].account) : person;
    if (!rendered) return { outcome: "refused", title: `${sentAs} cannot send this from here`, plan: [], press: undefined, twoStep: undefined, answer: "refused" };
    const plan = planOf(person, path, rendered, nameOf);
    switch (send.outcome) {
        case "refused":
            return { outcome: send.outcome, title: `You can view ${sentAs} but not act for it`, plan, press: undefined, twoStep: undefined, answer: "refused" };
        case "propose":
            return { outcome: send.outcome, title: `Propose for ${sentAs}`, plan, press: "Propose", twoStep: undefined, answer: "proposed" };
        case "propose-and-approve":
            return { outcome: send.outcome, title: `Propose for ${sentAs}`, plan, press: "Propose and approve", twoStep: undefined, answer: "proposed" };
        case "approve-and-send":
            // (Sent straight away only where the person's layer is the only one: a layer above it decides in its own way.)
            return path.length > 1
                ? { outcome: send.outcome, title: `Propose for ${sentAs}`, plan, press: "Approve and send on", twoStep: undefined, answer: "proposed" }
                : { outcome: send.outcome, title: `Send as ${sentAs}`, plan, press: "Approve and send", twoStep: ["Your approval", `Sent as ${sentAs}`], answer: "sent" };
    }
};

/**
 * WHOSE SETTINGS: the dock's own and what it resolves for an app are kept PER PERSON, PER ROLE ACCOUNT IN USE
 * (whatever path led there). The person's own are as they always were, by the person alone.
 */
export const settingsOwner = (person: string, path: RolePath): { person: string; role: string | undefined } => ({ person, role: path.length ? path[path.length - 1].account : undefined });
/** The name a device keeps a person's settings in a role under: beside the person's own, never the same. */
export const settingsSlot = (person: string, path: RolePath): string => (path.length ? `${person}/roles/${path[path.length - 1].account}` : person);
