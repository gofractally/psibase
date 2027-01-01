// ROLES IN THE DOCK: the rules, as plain functions (main.ts draws and acts by them; roles-hooks.ts answers what is
// so on the chain). The owner's spec: agents/board/pages/social-roles-spec.md, sections 2, 5 and 6.
//
// A SESSION is the person who is signed in and the roles they entered, outermost first: alice, acme-treasury,
// payroll. The account in use is the last of them. The level at any depth is the LOWEST level along the path.
//
// WHAT AN APP IS TOLD is the account in use and the level, and NEVER THE PERSON (`appSession`): an app presents the
// same interface whichever member is browsing.
import { accountNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import type { Action, Level } from "./roles-hooks";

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

/**
 * The words of one row of the Roles section. AN OWNED ACCOUNT says whose it is ("Owned by you"; "Owned by <via>" where
 * it is reached through another account) and NO LEVEL: an owner does everything, and "Approve" beside an account of
 * one's own means nothing to a person.
 */
export const roleRowWords = (role: { name: string; level: Level; public: boolean; owned: boolean; via?: string }, viaName: string, waiting: number, ready = 0): { name: string; small: string; level: string; waits: string } => ({
    name: role.name,
    small: role.owned ? (role.via ? `Owned by ${viaName}` : "Owned by you") : role.via ? `via ${viaName}` : role.public ? "Public" : "as yourself",
    level: role.owned || role.level === "none" ? "" : LEVEL_NAME[role.level],
    // (Waiting: what this person can still approve. Ready: approved, and only waiting to be sent.)
    waits: [waiting > 0 ? `${waiting} waiting` : "", ready > 0 ? `${ready} ready to send` : ""].filter(Boolean).join(" · "),
});

/** What a screen reader is told a row is for: the account, and its level or whose it is. */
export const roleRowLabel = (words: { name: string; small: string; level: string; waits: string }): string => `Act as ${words.name}: ${words.level || words.small}${words.waits ? `, ${words.waits}` : ""}`;

/**
 * THE STEP INTO A ROLE, from the registry's row for it as asked NOW. `of`: the account the row was asked for (the
 * account in use). AN OWNED ACCOUNT IS MARKED OWNED from the row's own `owned`, by the account it is reached
 * through where the row names one (`via`), else by the account asked for: a person's own owned account has no `via`.
 */
export const enteredFrom = (row: { account: string; level: Level; owned: boolean; via?: string }, of: string, name: string): Entered => ({ account: row.account, name, level: row.level, ...(row.owned ? { ownedBy: row.via ?? of } : {}) });

/**
 * THE ROWS AS THE MENU LISTS THEM, and whether the registry's answer was CUT OFF (`more` on its last row). The rows
 * the auth services told the registry come first, in the registry's order; the owned accounts after them, by name.
 */
export const MORE_WORDS = "More accounts are not shown";
export const rowsListed = <R extends { account: string; owned: boolean; more?: boolean }>(rows: readonly R[], nameOf: (account: string) => string = (a) => a): { rows: R[]; more: boolean } => ({
    rows: [...rows.filter((r) => !r.owned), ...rows.filter((r) => r.owned).sort((a, b) => nameOf(a.account).localeCompare(nameOf(b.account)) || a.account.localeCompare(b.account))],
    more: rows.length > 0 && rows[rows.length - 1].more === true,
});

/**
 * Who pays, said in the menu while in a role. WORDS ONLY: each account pays for its own step.
 */
export const billedWords = (person: string, role: string): string => `Your own step is charged to @${person}; what ${role} then does is charged to ${role}.`;

/** How deep a path of roles goes. One deeper is not entered, and a send along a longer one is refused in words. */
export const MAX_PATH = 5;

/** The same actions: as many, and each the same service, method and argument (the argument is never read: the same one, or not). */
export const sameActions = (a: readonly Action[], b: readonly Action[]): boolean => a.length === b.length && a.every((x, i) => x.service === b[i].service && x.method === b[i].method && Object.is(x.data, b[i].data));

/**
 * THE RELAY OF A SEND IN A ROLE (spec: "Each layer's approval is its own window", "The path is the stack alice
 * chose", "Every account's auth service has the last say"). THE STACK OF ROLES THE PERSON ENTERED IS UNWOUND, AND NO
 * OTHER PATH: the account in use's own auth service is handed THE WHOLE of what the app sends and the name of its
 * parent on the stack, and answers the action that parent must send; the parent's service is handed THAT; and so
 * on down to the person, WHOSE OWN SERVICE IS A LAYER LIKE ANY OTHER and has the last say. What it answers is sent.
 *
 * THE DOCK UNDERSTANDS NONE OF THE ACTIONS, picks no layer's next, and does not know which service asks and which
 * answers silently: it writes each answer's sender (the parent) and carries it on.
 *
 * `order`: the account in use first, the person last. `handed[i]`: what `order[i]` is to send. `at`: whose turn.
 */
export interface Relay {
    order: string[];
    at: number;
    handed: Action[][];
}
/** Undefined: the path is deeper than the dock's bound, and nothing is asked of anybody. */
export const relayStart = (person: string, path: RolePath, actions: Action[]): Relay | undefined => {
    if (path.length > MAX_PATH) return undefined;
    const order = [...path.map((step) => step.account).reverse(), person];
    return { order, at: 0, handed: [actions.map((action) => ({ ...action, sender: order[0] }))] };
};
/** The parent on the stack of the layer in turn: who is to send the action it answers. The person has none. */
export const parentOf = (relay: Relay): string | undefined => relay.order[relay.at + 1];
/** The layer in turn answered ACTIONS FOR ITS PARENT: it is the parent's turn, with that. Undefined: it has no parent (the person), and there is nobody to send it. */
export const relayOn = (relay: Relay, parentActions: readonly Action[]): Relay | undefined => {
    const parent = parentOf(relay);
    return parent === undefined ? undefined : { order: relay.order, at: relay.at + 1, handed: [...relay.handed.slice(0, relay.at + 1), parentActions.map((action) => ({ ...action, sender: parent }))] };
};
/** Back to a layer before: what the layers after it answered is forgotten, and it is asked again. */
export const relayBack = (relay: Relay, to: number): Relay => (to < 0 || to >= relay.at ? relay : { order: relay.order, at: to, handed: relay.handed.slice(0, to + 1) });
/**
 * A KEY OF A LAYER'S SET, as its auth service's plugin answered it: THE HASH OF THE CODE THAT CHECKS ITS SIGNATURES
 * (`checker`: the 32 bytes a claim for the key names that code by, whole) beside the key as that code reads it
 * (`data`). Both lowercase hex, as every byte that comes from the supervisor's frame (Supervisor host/roles-wire.ts
 * `WireKey`). THE CHECKER IS A HASH, NEVER AN ACCOUNT'S NAME: nothing here turns one into the other, shows it as a
 * name, or joins the two members into one text. The record is carried as it is, from the answer to the vault's
 * question and to the signing.
 */
export interface RoleKey {
    checker: string;
    data: string;
}
/** THE SAME KEY: the same key bytes under the same checker's code. The chain counts a claim for a key only where both are equal, so the same bytes under another hash is another key. Each is compared whole, as its text. */
const sameKey = (one: RoleKey, other: RoleKey): boolean => one.checker === other.checker && one.data === other.data;
/**
 * WHERE IT ENDS: the layer in turn answered A SET OF KEYS and how many of them it takes. The keys the vault signs
 * with: `needed` of the set that it holds. UNDEFINED: IT HOLDS TOO FEW (or the set makes no sense), AND NOTHING IS
 * SENT. Any layer may end it, the person's being only the commonest (one passkey: 1 of 1).
 */
export const keysToSign = (set: { keys: readonly RoleKey[]; needed: number }, held: readonly RoleKey[]): RoleKey[] | undefined => {
    const of = set.keys.filter((key, at) => set.keys.findIndex((first) => sameKey(first, key)) === at);
    const have = of.filter((key) => held.some((mine) => sameKey(mine, key)));
    return Number.isInteger(set.needed) && set.needed >= 1 && set.needed <= of.length && have.length >= set.needed ? have.slice(0, set.needed) : undefined;
};
/** The hash of a checker's code as the supervisor's frame tells it: all 64 hex digits, lowercase. Nothing shorter stands for one. */
const CHECKER_HASH = /^[0-9a-f]{64}$/;
const KEY_BYTES = /^(?:[0-9a-f]{2})*$/;
/**
 * THE KEYS OF A LAYER'S ANSWER, read strictly as they came from the supervisor's frame: a list of records, each the
 * hash's 64 hex digits and the key's, lowercase (two keys are compared as text). UNDEFINED: NOT A SET OF KEYS, whole:
 * a key told with a verify service's name (the record as it was), a name where the hash belongs, a hash of another
 * length (the first 16 digits of one, the form that left, among them). Nothing is signed with half a set.
 */
export const roleKeysOf = (said: unknown): RoleKey[] | undefined => {
    if (!Array.isArray(said)) return undefined;
    const keys: RoleKey[] = [];
    for (const one of said as (Partial<RoleKey> | null)[]) {
        if (!one || typeof one.checker !== "string" || !CHECKER_HASH.test(one.checker) || typeof one.data !== "string" || !KEY_BYTES.test(one.data)) return undefined;
        keys.push({ checker: one.checker, data: one.data });
    }
    return keys;
};
/** What is signed and sent when the layer in turn ends it: what that layer was handed. */
export const relaySends = (relay: Relay): Action[] => relay.handed[relay.at];
/** What the app's call is answered: "sent" where the account in use's own keys signed what it asked for; else it became something that waits, "proposed". */
export const relayAnswer = (relay: Relay): "sent" | "proposed" => (relay.at === 0 ? "sent" : "proposed");

/** What an account's auth service says of an action it was asked to send (its `working-on`): `none`, it keeps nothing waiting. */
export type WorkingState = "none" | "deciding" | "sent" | "declined";
/**
 * WHAT THE APP'S CALL IS ANSWERED, ASKED AFTER THE SEND. A layer above the one that signed may have RUN what it was
 * handed in that same transaction (an owned account: its owner's send is its own; a shared account whose proposal
 * needed no more approvals) or may keep it waiting (a proposal). Each such layer's own auth service is asked about
 * the first action it was handed, and its word (the hook's `working-state`) is read as what it means:
 *   `none`      it keeps nothing of it waiting: it ran there.
 *   `sent`      it sent it: it ran.
 *   `deciding`  its approvers are asked: IT WAITS.
 *   `declined`  it decided not to send an action like this, or let one run out: of THIS send that says neither
 *               (the service matches by the action, and an earlier one like it may be what it speaks of).
 * ANY LAYER WAITS: "proposed". Else, where one's word says neither or it COULD NOT BE ASKED (undefined, or the
 * asking failed): by position, as before (`relayAnswer`). Else every layer ran it: "sent".
 */
export const ranOrWaits = (state: WorkingState | undefined): "ran" | "waits" | undefined => (state === "none" || state === "sent" ? "ran" : state === "deciding" ? "waits" : undefined);
export const relayAnswerAsked = async (relay: Relay, workingOn: (account: string, action: Action) => Promise<WorkingState | undefined>): Promise<"sent" | "proposed"> => {
    if (relay.at === 0) return "sent";
    const said = (await Promise.all(relay.order.slice(0, relay.at).map((account, i) => (relay.handed[i]?.[0] ? workingOn(account, relay.handed[i][0]).catch(() => undefined) : Promise.resolve(undefined))))).map(ranOrWaits);
    if (said.includes("waits")) return "proposed";
    return said.includes(undefined) ? relayAnswer(relay) : "sent";
};

/**
 * THE DOCK'S OWN APPROVAL, BEFORE ANY KEY IS USED. A send in a role ends where a layer answers keys. If NO LAYER ON
 * THE WAY SHOWED THE PERSON A PAGE OF ITS OWN (an owned account's service has none; a person's own answers keys at
 * once; a shared account whose keys this device holds answers at once too), the person has been shown nothing of
 * what is signed: the dock then shows its own sheet, and no key is asked for until "Approve". Where a layer's own
 * page was shown, that page was the asking, and there is no second one. Not in a role: never.
 *   `shown`: the layers whose page was shown and went on; `pageUp`: the layer in turn answered from its page;
 *   `approved`: the person already approved this send on the dock's sheet.
 *
 * WHERE ANOTHER APP'S PLUGIN ADDED AN ACTION to what the app asked for (`Action.added`), THE DOCK'S SHEET IS ALWAYS
 * DUE, whatever page a layer showed: a layer's page is its service's own and need not show whose action each is, and
 * that the person allowed the added action is the adding plugin's word alone. The press on the dock's sheet, which
 * lists every action and says who added which, is the person's OK.
 */
export const mustApprove = (relay: Relay, seen: { shown: readonly number[]; pageUp: boolean; approved: boolean }): boolean =>
    relay.order.length > 1 && !seen.approved && ((relay.handed[0] ?? []).some((action) => action.added !== undefined) || (!seen.pageUp && seen.shown.length === 0));

/** How much of an argument the sheet's "Details" shows: its size always, and this many bytes of it. */
export const MAX_SHOWN_BYTES = 256;
export interface ApprovalSheet {
    /** "As <account>": the account in use. */
    title: string;
    /** THE DOCK'S OWN SENTENCE OF WHAT "Approve" DOES, over the list: who signs, where, as whom it is sent, and that it may wait. Nothing the app wrote is in it. */
    says: string;
    /** The dock's own line over the list: whose naming the lines under it are. */
    named: string;
    /** EVERY action the app asked for, in order. `added`: the dock's own line under one that another app's plugin added, "Added by <that app>"; an action of the app's own has none. */
    actions: { line: string; details: string; added?: string }[];
    approve: string;
    cancel: string;
}
/**
 * WHAT THE SHEET SAYS: the account; THE DOCK'S OWN SENTENCE of what "Approve" does (issue 2701: the surface that
 * takes an approval says in its own fixed words what is approved); and every action of `handed[0]` (WHAT THE APP
 * ASKED FOR, never what a layer made of it), in order, each as "<service> · <method>", its argument behind
 * "Details": the size, and the bytes up to a bound. A line is the app's own naming (the method is any text it
 * chose): it is drawn set apart as the app's, under the dock's line that says so (approvals.ts `approvalBody`).
 *
 * UNDER AN ACTION ANOTHER APP'S PLUGIN ADDED (`Action.added`): "Added by <that app>", the dock's own words and
 * NOTHING MORE. The dock says what it knows; that the person allowed the action is the adding plugin's word, which
 * no host can check, and the sheet never vouches for it. `appNamed`: an app as the dock's sentences name one
 * (arrive.ts `namedApp`).
 */
export const approvalOf = (relay: Relay, nameOf: (account: string) => string, appNamed: (app: string) => string = (app) => `@${app}`): ApprovalSheet => ({
    title: `As ${nameOf(relay.order[0])}`,
    says: `Approve signs the actions below on this device and sends them as ${nameOf(relay.order[0])}. If ${nameOf(relay.order[0])} needs more approvals, they wait as a proposal.`,
    named: "What the app asked to send, as it named it:",
    actions: (relay.handed[0] ?? []).map((action) => {
        const hex = typeof action.data === "string" && /^(?:[0-9a-f]{2})*$/i.test(action.data) ? action.data : undefined;
        const bytes = hex === undefined ? 0 : hex.length / 2;
        return {
            line: `${action.service} · ${action.method.slice(0, 64)}`,
            details: hex === undefined ? "Its contents cannot be shown" : bytes === 0 ? "Nothing more is sent with it" : `${bytes} ${bytes === 1 ? "byte" : "bytes"}: ${hex.slice(0, 2 * MAX_SHOWN_BYTES)}${bytes > MAX_SHOWN_BYTES ? "…" : ""}`,
            ...(action.added === undefined ? {} : { added: `Added by ${appNamed(action.added)}` }),
        };
    }),
    approve: "Approve",
    cancel: "Cancel",
});
/**
 * THE ORDER OF IT: where the sheet is due, the person is asked FIRST, and the keys are asked for only after
 * "Approve". Anything but a yes: no key is asked for. Where it is not due the person is not asked a second time.
 */
export const keysAfterApproval = async <K>(due: boolean, ask: () => Promise<boolean>, keys: () => Promise<K>): Promise<{ approved: true; keys: K } | { approved: false }> => {
    if (due && (await ask()) !== true) return { approved: false };
    return { approved: true, keys: await keys() };
};

/**
 * WHO IS HANDED THE WHOLE of what an account is to send: ONLY THAT ACCOUNT'S OWN AUTH SERVICE, as the accounts
 * service says it. Not an ordinary app's ask page (it sees its own call and no more), and not the auth service of
 * another account. Not answered: nobody.
 */
export const mayHandWhole = (page: { service: string }, authServiceOfAccount: string | undefined): boolean => !!authServiceOfAccount && page.service === authServiceOfAccount;

/**
 * THE STEP STRIP across the top of the window: the names of the path the dock already knows, the account in use
 * first, "You" last ("Trade Union › Larimer LLC › You"), the layer whose turn it is marked. The dock's whole part
 * of the window, with the title bar, Back and Cancel.
 */
export interface StripStep {
    account: string;
    label: string;
    state: "done" | "now" | "later";
}
export const stripOf = (relay: Relay, nameOf: (account: string) => string): StripStep[] =>
    relay.order.map((account, i) => ({ account, label: i === relay.order.length - 1 ? "You" : nameOf(account), state: i < relay.at ? "done" : i === relay.at ? "now" : "later" }));

/** A level along the path that does not let the person act: said in the window, and nothing is asked of any service. */
export const viewRefusal = (person: string, path: RolePath, nameOf: (account: string) => string): string | undefined => {
    const level = levelOf(path);
    return path.length && (level === "view" || level === "none") ? `You can view ${nameOf(path[path.length - 1].account)} but not act for it` : undefined;
};

/**
 * WHOSE SETTINGS: the dock's own and what it resolves for an app are kept PER PERSON, PER ROLE ACCOUNT IN USE
 * (whatever path led there). The person's own are as they always were, by the person alone.
 */
export const settingsOwner = (person: string, path: RolePath): { person: string; role: string | undefined } => ({ person, role: path.length ? path[path.length - 1].account : undefined });
/** The name a device keeps a person's settings in a role under: beside the person's own, never the same. */
export const settingsSlot = (person: string, path: RolePath): string => (path.length ? `${person}/roles/${path[path.length - 1].account}` : person);

/**
 * The name the stack of `account` is kept under across a reload of the dock's page, in THIS TAB's store. The dock
 * reads and writes it through its door by network (by-network.ts): an account of another chain under the same name
 * finds no stack here.
 */
export const ROLE_KEY = (account: string) => `psibase-home-role:${account}`;

/**
 * The role stack as Home keeps it across a reload of its page, read strictly; anything else is no stack. (A rung is an
 * account, by the tree's one rule for its name, packages/shared-ui/lib/account-form.ts: it may begin with a digit.)
 */
export const keptPath = (text: string | null): Entered[] => {
    try {
        const kept: unknown = JSON.parse(text ?? "null");
        if (!Array.isArray(kept) || kept.length > MAX_PATH) return [];
        const ok = kept.every((s: Partial<Entered> | null) => !!s && typeof s.account === "string" && accountNamePattern.test(s.account) && typeof s.name === "string" && s.name.length <= 64 && (s.level === "view" || s.level === "propose" || s.level === "approve") && (s.ownedBy === undefined || typeof s.ownedBy === "string"));
        return ok ? (kept as Entered[]).map((s) => ({ account: s.account, name: s.name, level: s.level, ...(s.ownedBy ? { ownedBy: s.ownedBy } : {}) })) : [];
    } catch {
        return [];
    }
};

/** Why the dock's ask of an app's plugin is failed when the host's session changed under it (carry.ts). */
export const SESSION_ENDED = "the session ended";
/**
 * A READ OF THE DOCK'S THAT A MOVE OF HOST DOES NOT LOSE. When a role is entered or left, the dock's channel to an
 * app's plugin moves to the host of the account now told: what was asked of the host before is failed, with
 * `SESSION_ENDED`. A read made at that moment (the Roles of the account now in use, read the moment the role
 * changes) was dropped, and the menu's section stayed empty until something read again (seen: one walk in four).
 *
 * THE HOST THAT WENT DID NOT ANSWER, AND NOBODY DID: the read is asked again, of the host that is there now, EVERY
 * TIME that happens, for as long as `still()` says the answer is wanted. IT IS NOT COUNTED. One move is told as two
 * states ("starting" on no host, then the next host's number) and each ends what was asked; two moves one after the
 * other (the page's own confirming of the stack it kept, then a press of "Return to") are four. A read that gave up
 * after a set number of them said "could not be read" though no host had failed and none had answered (seen: one
 * walk in twenty).
 *
 * NOTHING IS ASKED BY THE CLOCK, and nothing twice for one state: an asking again follows one state the supervisor
 * said, the only thing that fails an ask with these words (carry.ts). ANY ANSWER IS THE READ'S, AT ONCE: what was
 * asked for, or a failure somebody answered (a host's refusal, the account changed, the carrier's own "no answer").
 */
export const readThrough = async <T>(read: () => Promise<T>, still: () => boolean): Promise<T> => {
    for (;;) {
        try {
            return await read();
        } catch (error) {
            if (!still() || (error as Error | null)?.message !== SESSION_ENDED) throw error;
        }
    }
};
/**
 * NOTHING OF A ROLE BEFORE THE PERSON IS KNOWN. `known`: who the network has answered is signed in (arrive.ts
 * `knownWho`): an account; null, nobody; UNDEFINED, IT HAS NOT ANSWERED (a slow line, or a node that cannot be
 * reached: the dock then says so and shows no role).
 *   `stackOnStart`  the stack kept across a reload is taken up again only for an account the network has answered,
 *                   and only the one kept UNDER THAT ACCOUNT (`kept` reads the tab's store by account: nothing is
 *                   read for anybody else, or while nobody is known);
 *   `stackFor`      what is drawn, or said to a frame, of the stack in use: the stack for a known account, and none
 *                   at all otherwise.
 */
export const stackOnStart = (known: string | null | undefined, kept: (account: string) => string | null): Entered[] => (typeof known === "string" && known !== "" ? keptPath(kept(known)) : []);
export const stackFor = <S>(known: string | null | undefined, stack: readonly S[]): readonly S[] => (typeof known === "string" && known !== "" ? stack : []);
/**
 * WHO THE PAGE OF `app` IS TOLD IS SIGNED IN, by the dock's own answer to its page (`session`, `accounts`): the same
 * account its plugin is told (`roleWordFor`). The auth service of the first account entered, and the person's own, are
 * told the PERSON; a deeper rung's service the rung below; any other app the account in use. UNDEFINED: not known yet
 * (the stack is not confirmed): the page is answered when it is, never with a guess.
 */
export const shownAccount = (person: string | null, stack: readonly string[], confirmed: boolean, auth: readonly string[], app: string): string | null | undefined => {
    const word = roleWordFor(person, stack, confirmed, auth, app);
    return word.role === "none" ? person : word.role === "role" ? word.as : undefined;
};

/** The blocking notice of a role that was left without the person asking: read, and acknowledged with OK, before anything goes out as the person. */
export const roleLeftWords = (name: string, person: string): string => `You are no longer acting as ${name}. You are now yourself, ${person}.`;
/** What a held send is answered: the role's confirmation is under way. */
export const HELD_CONFIRMING = "The account you act as is still being confirmed. Try again in a moment";
/**
 * IS WHAT AN APP SENDS HELD, whatever the stack says? The words it is answered with, or null (the stack decides:
 * `roleWordFor`). `left`: the name of a role that was left WITHOUT THE PERSON ASKING (the frame did not confirm it)
 * and whose notice the person has not acknowledged yet: until they press OK NOTHING GOES OUT, least of all as the
 * person, who may believe they still act as the role (the stack is already empty then, so the stack alone would
 * answer "no role: sign as the person"). And a stack in use that the frame has not confirmed yet holds as it did.
 */
export const sendHold = (person: string | null, stack: readonly string[], confirmed: boolean, left: string | null): string | null => {
    if (left !== null) return `You are no longer acting as ${left}. Nothing was sent: press OK in the notice first`;
    return person && stack.length && !confirmed ? HELD_CONFIRMING : null;
};

/** The words where a rung could not be entered and the rungs below it are kept: plain, naming the two accounts. */
export const notEnteredWords = (name: string, through: string): string => `${name} could not be entered through ${through} yet`;
/** How long the dock's small notice of a send that became a proposal stays up by itself. */
export const PROPOSED_NOTE_MS = 20_000;
/** The dock's small notice: its words, whether it has the press to the account's page, and when it goes by itself (undefined: it does not). */
export type RoleNote = { words: string; page: boolean; until?: number };
/**
 * THE DOCK'S SMALL NOTICE, AS IT IS PUT UP. "proposed": a send became a proposal; it has the press to the account's
 * page and goes by itself after `PROPOSED_NOTE_MS` (the proposal is there to be seen on that page). "not-entered": a
 * rung could not be entered and the person stays where they were; nothing else on the screen says so, so it STAYS
 * until it is closed or the role changes (seen: gone after 20 s, and a person who looked later saw only that the
 * press had done nothing).
 */
export const roleNoteOf = (kind: "proposed" | "not-entered" | "unread", words: string, now: number): RoleNote =>
    kind === "proposed" ? { words, page: true, until: now + PROPOSED_NOTE_MS } : { words, page: false };
/** The notice after something happened: the time is `now`, it was closed, or the role in use changed. Undefined: none is up. */
export const roleNoteAfter = (note: RoleNote | undefined, what: { now: number } | "closed" | "role-changed"): RoleNote | undefined => {
    if (!note || typeof what === "string") return undefined;
    return note.until !== undefined && what.now >= note.until ? undefined : note;
};
/**
 * THE STACK IS CONFIRMED AS FAR DOWN AS IT CAN BE. The frame confirms a whole stack or none (`tell` rejects with its
 * words). Where it does not, the stack WITHOUT ITS LAST RUNG is asked, and so on: THE RUNGS THAT DO CONFIRM ARE KEPT,
 * and only what is above them is left (an account entered through another whose own service cannot say yet that
 * this person may act there does not cost the person the role they entered it from). `kept`: how many rungs are
 * confirmed (0: none, the role is left whole), with what `tell` answered for them; `why`: the words of the first
 * refusal, where there was one.
 *
 * ONE FAILED ANSWER DOES NOT COST A RUNG. The frame asks each rung's own service the level NOW, and one such read
 * may fail for a moment (seen on a chain: a stack three deep came back two deep after a page load). So BEFORE A RUNG
 * IS DROPPED the stack that includes it is asked again: `tries` times in all (CONFIRM_TRIES), with `wait` between
 * (CONFIRM_WAIT_MS; given by a test so that it does not sleep). A refusal that repeats on every try drops the rung
 * as before. A stack that confirms at the first try costs one request and no wait.
 *
 * `unread`: THE STACK COULD NOT BE READ (a failure that is not the frame's refusal, `isRefusal`). Nothing is
 * concluded and no rung is dropped, whatever was refused on the way: the caller keeps the whole stack and asks again.
 */
export const confirmDown = async <T>(
    stack: readonly string[],
    tell: (stack: readonly string[]) => Promise<T>,
    { tries = CONFIRM_TRIES, wait = () => new Promise<void>((go) => setTimeout(go, CONFIRM_WAIT_MS)) }: { tries?: number; wait?: () => Promise<void> } = {},
): Promise<{ kept: number; said?: T; why?: string; unread?: true }> => {
    let why: string | undefined;
    for (let kept = stack.length; kept > 0; kept--) {
        for (let tried = 1; tried <= Math.max(1, tries); tried++) {
            if (tried > 1) await wait();
            try {
                return { kept, said: await tell(stack.slice(0, kept)), ...(why === undefined ? {} : { why }) };
            } catch (e) {
                // IT COULD NOT BE READ (anything that is not the frame's refusal): NOTHING IS CONCLUDED, of this
                // rung or of any other. No rung is dropped; the caller keeps the stack, sends nothing and asks again.
                if (!isRefusal(e)) return { kept: 0, unread: true, why: String((e as Error)?.message ?? e) };
                why ??= String((e as Error)?.message ?? e);
            }
        }
    }
    return { kept: 0, ...(why === undefined ? {} : { why }) };
};
/**
 * THE FRAME'S ANSWER WHERE IT DOES NOT CONFIRM A STACK CARRIES A CODE (Supervisor host/acting.ts `stackVerdict`), and
 * the dock acts on the code, never on the words. "refused": the chain and the accounts' own services WERE READ and do
 * not say this person may: the role is left. ANYTHING ELSE (the code "unread"; no answer; no frame yet) is "it could
 * not be read": nothing is concluded.
 */
export const REFUSED = "refused";
export const isRefusal = (failure: unknown): boolean => (failure as { code?: unknown } | null)?.code === REFUSED;
/** A failure of the frame's as the dock's carrier gives it on: its words, with its code where it said one. */
export const failureOf = (message: unknown, code: unknown, otherwise: string): Error => Object.assign(new Error(typeof message === "string" ? message.slice(0, 300) : otherwise), typeof code === "string" ? { code: code.slice(0, 32) } : {});
/** The dock's small notice while the role in use cannot be confirmed: said once that has lasted (`saysUnread`). */
export const cantConfirmWords = (name: string): string => `Can't confirm ${name} just now`;
/** What a send is answered meanwhile. */
export const unreadHeldWords = (name: string): string => `${cantConfirmWords(name)}. Nothing was sent`;
/** Whether it has lasted: `askings` have gone by without the stack being read (the first is not said; a moment is nothing to tell). */
export const UNREAD_SAID_AFTER = 2;
export const saysUnread = (askings: number): boolean => askings >= UNREAD_SAID_AFTER;
/** How often a stack is asked before its last rung is dropped, and how long is waited between (`confirmDown`). */
export const CONFIRM_TRIES = 3;
export const CONFIRM_WAIT_MS = 400;

/** The name of the event an auth service's client plugin says to the dock when the members of an account of its own changed (the contract's calling note). */
export const MEMBERS_CHANGED = "roles_members_changed";

/**
 * THE BLOCK AN EVENT IS OF, as the supervisor's frame says it with the event; undefined: it said none. The node sends
 * an event when its transaction runs, and a query answers the new state only when that block is done: so WHAT IS READ
 * BECAUSE OF AN EVENT IS READ AT ITS BLOCK OR AFTER, or the read answers what was true before (seen on a chain: a
 * person taken out of an account was confirmed in it once more, at once, and no notice came).
 */
export const eventBlockOf = (said: unknown): number | undefined => (typeof said === "number" && Number.isSafeInteger(said) && said > 0 && said <= 0xffff_ffff ? said : undefined);

/** What the frame is asked when the stack in use is said to it (`roles-use`): the stack, and the block an event that caused the asking is of. */
export const roleUse = (stack: readonly string[], atLeast?: number): { account?: string; stack?: string[]; atLeast?: number } =>
    stack.length ? { account: stack[stack.length - 1], stack: [...stack], ...(eventBlockOf(atLeast) === undefined ? {} : { atLeast }) } : {};
/**
 * A SEND IN A ROLE GOES ON ONLY IF THE STACK IS STILL THE ONE IT WAS MADE IN. Before each send the frame is asked to
 * confirm the stack again (the check a send needs anyway: a person taken out of the account since they entered it
 * must not send as it). `before`: the stack the send was made in; `after`: the stack as it is once the frame has
 * answered; `left`: the name of a role left whole just now (its notice is up). The words the send is answered with
 * (nothing was sent), or null: nothing changed, it goes on.
 */
export const sendAfterConfirm = (before: readonly string[], after: readonly string[], left: string | null, confirmed: boolean, name: (account: string) => string = (account) => account): string | null => {
    if (left !== null) return `You are no longer acting as ${left}. Nothing was sent`;
    if (before.join() !== after.join()) return "The account you act as has changed. Nothing was sent";
    // (THE STACK COULD NOT BE READ AGAIN: it is kept, and NOTHING GOES OUT on a confirmation that did not happen.)
    return after.length > 0 && !confirmed ? unreadHeldWords(name(after[after.length - 1])) : null;
};

/**
 * A QUESTION HAS THREE STATES: not asked, COULD NOT BE ASKED (nobody is known to ask for yet; the node did not
 * answer), and ANSWERED. Only an answer is an answer: "could not ask" is never taken for "asked, and there is none",
 * and nothing is kept from it.
 */
export const COULD_NOT_ASK = "could not ask";
/** The failure of a question that could not be put, or was not answered. */
export const couldNotAsk = (why: string): Error => new Error(`${COULD_NOT_ASK}: ${why}`);

/**
 * WHAT IS KNOWN OF THE ACCOUNTS ONE ACCOUNT MAY ACT AS (the Roles section of the account's panel): the three states of
 * a question. Undefined: not answered yet (asked, and on its way). `COULD_NOT_ASK`: it could not be asked. `{ answer }`:
 * answered, and the answer may be none.
 */
export type RolesKnown<R> = { answer: readonly R[] } | typeof COULD_NOT_ASK | undefined;
/** The press that asks again, where the accounts could not be read (the `data-do` of the button). */
export const ROLES_AGAIN = "roles-again";
/**
 * WHAT THE ROLES SECTION DRAWS, from what is known. THE THREE STATES NEVER LOOK ALIKE: an answer of none says there
 * are none; a question that could not be asked says THAT, with the press that asks again, and never "none"; and
 * while nothing is answered yet the section keeps its place with an empty line, and says neither.
 * `inRole`: the name of the account in use where the person acts in a role (its own roles are asked, and the words
 * are about it); undefined for the person themselves.
 */
export type RolesDrawn<R> =
    | { draw: "waiting" }
    | { draw: "rows"; rows: readonly R[] }
    | { draw: "none"; words: string }
    | { draw: "failed"; words: string; again: { press: typeof ROLES_AGAIN; label: string } };
export const rolesDrawn = <R>(known: RolesKnown<R>, inRole?: string): RolesDrawn<R> => {
    if (known === undefined) return { draw: "waiting" };
    if (known === COULD_NOT_ASK) return { draw: "failed", words: "Shared accounts could not be read.", again: { press: ROLES_AGAIN, label: "Try again" } };
    if (known.answer.length) return { draw: "rows", rows: known.answer };
    return { draw: "none", words: inRole === undefined ? "You have no shared accounts yet." : `${inRole} has no roles of its own.` };
};
/**
 * THE ROLES SECTION'S QUESTION, KEPT: what is known for ONE account (the account in use), asked with `ask` and said
 * to `changed` whenever what is known changes.
 *   `read(of)`    asks for `of`. What is known of ANOTHER account is dropped at once; what is known of the same one
 *                 stays up until the new word is in. However it fails it COULD NOT BE ASKED, and that replaces an
 *                 earlier answer: rows that could not be read again are not shown as if they had been.
 *   `again(of)`   the person's "Try again": the failure's line comes down (nothing is answered yet), and it is asked.
 *   `forget()`    the account in use changed, or nobody is signed in: nothing is known, and a word on its way for
 *                 the account before is dropped.
 * `unread(of, why)`: told WHY, in the failure's own words, each time the section turns to "could not be read" (the
 * section says only that; whoever looks at the page's console, a walk too, reads the reason there). Not told of a
 * failure nobody waits for any more (another account, or a later asking).
 */
export const rolesAsked = <R>(ask: (of: string) => Promise<readonly R[]>, changed: () => void, unread?: (of: string, why: string) => void) => {
    let kept: { of: string; known: RolesKnown<R> } | undefined;
    let asking: object | undefined;
    const read = (of: string): Promise<void> => {
        const mine = {};
        asking = mine;
        if (kept?.of !== of) kept = { of, known: undefined };
        let why: string | undefined;
        return ask(of)
            .then(
                (rows): RolesKnown<R> => ({ answer: rows }),
                (failure: unknown): RolesKnown<R> => {
                    why = String((failure as Error | null)?.message ?? failure);
                    return COULD_NOT_ASK;
                },
            )
            .then((known) => {
                if (asking !== mine) return;
                asking = undefined;
                kept = { of, known };
                if (why !== undefined) unread?.(of, why);
                changed();
            });
    };
    return {
        known: (of: string): RolesKnown<R> => (kept?.of === of ? kept.known : undefined),
        read,
        again: (of: string): Promise<void> => {
            kept = { of, known: undefined };
            changed();
            return read(of);
        },
        forget: (): void => {
            kept = undefined;
            asking = undefined;
        },
    };
};

/**
 * `ask`, UNTIL IT IS ANSWERED. Whatever way it fails it could not be asked, and it is asked again after `wait(n)`
 * (n: the askings so far), for as long as `still()` says the answer is wanted. `{ answer }`: what was answered, which
 * may itself be "none". Undefined: no longer wanted; NOTHING WAS ANSWERED, and the caller concludes nothing.
 */
export const askTillAnswered = async <T>(ask: () => Promise<T>, still: () => boolean, wait: (asked: number) => Promise<void>): Promise<{ answer: T } | undefined> => {
    for (let asked = 1; ; ++asked) {
        if (!still()) return undefined;
        try {
            return { answer: await ask() };
        } catch {
            if (!still()) return undefined;
            await wait(asked);
        }
    }
};

/**
 * ONE ANSWER KEPT, about one subject (the auth service of the account in use, say). `read(of, ask)` asks once for a
 * subject however many want it meanwhile, and KEEPS ONLY AN ANSWER: where `ask` resolves undefined (nothing was
 * answered) nothing is kept and the next `read` asks anew. `known(of)`: the answer kept for that very subject.
 * `forget()`: the subject changed; an answer on its way for the one before is dropped.
 */
export const oneAnswer = <T>() => {
    let kept: { of: string; answer: T } | undefined;
    let asking: { of: string; done: Promise<boolean> } | undefined;
    return {
        known: (of: string): { answer: T } | undefined => (kept?.of === of ? { answer: kept.answer } : undefined),
        forget: (): void => {
            kept = undefined;
            asking = undefined;
        },
        /** Resolves whether there is now an answer for `of`. */
        read: (of: string, ask: () => Promise<{ answer: T } | undefined>): Promise<boolean> => {
            if (kept?.of === of) return Promise.resolve(true);
            if (asking?.of === of) return asking.done;
            const mine: { of: string; done: Promise<boolean> } = {
                of,
                done: ask()
                    .catch(() => undefined)
                    .then((said) => {
                        if (asking !== mine) return kept?.of === of;
                        asking = undefined;
                        if (said) kept = { of, answer: said.answer };
                        return !!said;
                    }),
            };
            asking = mine;
            return mine.done;
        },
    };
};

/** The words for a send that became a proposal: the dock's own notice, and what the page that sent is answered (with the kind "proposed"). */
export const proposedWords = (name: string): string => `Proposed for ${name} — waiting for approval`;

/** What an app is in the stack in use: not in a role; not known yet; or in one, told `as`, with `rungs` rungs to unwind for what it sends. */
export type RoleWord = { role: "none" | "unknown" } | { role: "role"; as: string; rungs: number };
/**
 * WHAT `app` IS ANSWERED when its frame asks whether it is used in a role, AND THE RUNG WHAT IT SENDS IS UNWOUND FROM.
 * `stack`: the accounts entered, in order. `auth`: the auth services as the supervisor's frame read them from the
 * chain (never the registry's rows of the person): `auth[0]` the person's own, `auth[i + 1]` that of `stack[i]`.
 *
 * AN ORDINARY APP is told the account in use, and the whole stack is unwound for it. THE AUTH SERVICE OF AN ACCOUNT ON
 * THE STACK is told THE RUNG DIRECTLY BELOW that account, never further down, and what it sends as that account is
 * unwound FROM THAT RUNG downward: the first account's own service (and the person's own) acts for the person, no
 * role; a deeper one is told the account it was entered from (the union's service never learns the person). The
 * mirror of the supervisor's `toldAs` (host/acting.ts).
 */
export const roleWordFor = (person: string | null, stack: readonly string[], confirmed: boolean, auth: readonly string[], app: string): RoleWord => {
    if (!person || stack.length === 0) return { role: "none" };
    if (!confirmed || auth.length !== stack.length + 1) return { role: "unknown" };
    const rung = auth.lastIndexOf(app) - 1;
    if (rung > 0) return { role: "role", as: stack[rung - 1], rungs: rung };
    if (rung === 0 || rung === -1) return { role: "none" };
    return { role: "role", as: stack[stack.length - 1], rungs: stack.length };
};
