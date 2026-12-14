// ROLES IN THE DOCK: the rules, as plain functions (main.ts draws and acts by them; roles-hooks.ts answers what is
// so on the chain). The owner's spec: agents/board/pages/social-roles-spec.md, sections 2, 5 and 6.
//
// A SESSION is the person who is signed in and the roles they entered, outermost first: alice, acme-treasury,
// payroll. The account in use is the last of them. The level at any depth is the LOWEST level along the path.
//
// WHAT AN APP IS TOLD is the account in use and the level, and NEVER THE PERSON (`appSession`): an app presents the
// same interface whichever member is browsing.
import type { Level, Outcome, SendOutcome } from "./roles-hooks";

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
export const entered = (person: string, path: RolePath, role: Entered): RolePath => (role.level === "none" || role.account === person || path.some((step) => step.account === role.account) ? path : [...path, role]);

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

/**
 * THE APPROVAL WINDOW IN A ROLE (spec section 6): the title the dock's own bar of the window carries, the line under
 * it, the one press that goes on, and what the app's call is answered with. The body stays the target app's own
 * description of what is sent; the dock words none of that.
 */
export interface RoleAsk {
    outcome: Outcome;
    title: string;
    /** One line of the dock's own under the description: what happens next. */
    line: string;
    /** The press that goes on; none where the send is refused (only Close). */
    press: string | undefined;
    /** Two sends, said as two steps under the press ("Approve and send"). */
    twoStep: [string, string] | undefined;
    /** What the app's call is answered with when the person goes on. */
    answer: "refused" | "proposed" | "sent";
}
const orList = (names: readonly string[]): string => (names.length > 1 ? `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}` : (names[0] ?? "an approver"));
/** `needed`: the approvals the deciding account's record needs in all. */
export const roleAsk = (path: RolePath, send: SendOutcome, needed: number, nameOf: (account: string) => string): RoleAsk => {
    const last = path[path.length - 1];
    const sentAs = last?.account ?? "";
    // ("Acme Treasury, for Payroll": the account that decides, then the account under it the send is for.)
    const forWhom = last?.ownedBy ? `${nameOf(last.ownedBy)}, for ${nameOf(sentAs)}` : nameOf(sentAs);
    switch (send.outcome) {
        case "refused":
            return { outcome: send.outcome, title: `You can view ${nameOf(sentAs)} but not act for it`, line: "Nothing was sent.", press: undefined, twoStep: undefined, answer: "refused" };
        case "propose":
            return { outcome: send.outcome, title: `Propose for ${forWhom}`, line: `${orList(send.canApprove)} must approve. ${needed === 1 ? "1 approval is" : `${needed} approvals are`} needed.`, press: "Propose", twoStep: undefined, answer: "proposed" };
        case "propose-and-approve":
            return { outcome: send.outcome, title: `Propose for ${forWhom} — ${needed - send.approvalsNeededAfter} of ${needed} after you`, line: `Your approval is added now. ${orList(send.canApprove)} must approve too.`, press: "Propose and approve", twoStep: undefined, answer: "proposed" };
        case "approve-and-send":
            return { outcome: send.outcome, title: `Send as ${nameOf(sentAs)}`, line: "Your approval is the only one needed. It is sent straight away.", press: "Approve and send", twoStep: ["Your approval", `Sent as ${nameOf(sentAs)}`], answer: "sent" };
    }
};

/**
 * WHOSE SETTINGS: the dock's own and what it resolves for an app are kept PER PERSON, PER ROLE ACCOUNT IN USE
 * (whatever path led there). The person's own are as they always were, by the person alone.
 */
export const settingsOwner = (person: string, path: RolePath): { person: string; role: string | undefined } => ({ person, role: path.length ? path[path.length - 1].account : undefined });
/** The name a device keeps a person's settings in a role under: beside the person's own, never the same. */
export const settingsSlot = (person: string, path: RolePath): string => (path.length ? `${person}/roles/${path[path.length - 1].account}` : person);
