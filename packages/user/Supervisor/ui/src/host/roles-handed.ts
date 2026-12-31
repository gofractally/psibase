// WHAT THE DOCK IS HANDED OF A TRANSACTION SENT WHILE A ROLE IS IN USE (./roles-submit.ts hands it on).
//
// The door (./consent.ts) passed the transaction as the person's. In a role nothing is signed here: the dock unwinds
// the actions, and the person approves them on the dock's sheet. So what the dock is handed IS what the person is
// asked about, and it is held to the door's answer:
//
//   the actions   the door's checked ones, byte for byte, all of them and no other (`passedBy`);
//   who added     each action with the app whose plugin built it: the app of its service (./consent.ts `ownerOf`: a
//                 service that names a front is its front's). The door passes an action only as the page's app's, as
//                 an app's whose plugin said the person allowed it (the broker's `joined`), or as the app's under
//                 whose own kept permission the whole transaction is (the broker's `under`). An action of any other
//                 app: nothing is handed;
//   the list      the apps other than the page's that added, each with how it said the person allowed it (`once`;
//                 `standing`, which is also what `under` means). `how` is kept for the record and decides nothing:
//                 the dock's sheet is due for every one. Each app on it has an action, is there once, and is not the
//                 page's own.
//
// Evidence stays refused in a role (./roles-submit.ts `whyNotHanded`).
//
// NUMBERS AND THE WIRE. The frame holds a send's actions by their NUMBERS (./consent.ts `HostTransaction`); the dock's
// wire carries NAMES (./roles-wire.ts). The two forms meet in the two functions below and nowhere else:
//   `wireOfSend`  numbers -> names, where a send leaves for the dock (`forDock`, its one caller);
//   `sendOfWire`  names -> numbers, where names come back to be held to the door's answer (`passedBy`) or to be
//                 sent as the person (../supervisor.ts `rolesSend`).
// A NAME ON THE WIRE IS THE NUMBER'S OWN TEXT: a method's is in small letters, whatever spelling the plugin that
// made the action used (the number keeps no capitals), so a hook that decides by a method's text compares by its
// number. A SERVICE OR A METHOD WHOSE NUMBER SPELLS NO NAME (its text begins `#`) IS NOT SENT IN A ROLE: the person
// would be asked to approve `#` and thirteen letters. Refused in words (`NOT_SPELLED`); nothing of it is handed over.
// (So is a service that is an account's numbered sub-account, `relay+255`: the codec numbers a literal name only.)
//
// (Loaded with the door, where a send is handed on: ./consent.ts is not in a page's first load, and ./roles-submit.ts is.
// The codec that numbers a name comes with ./transaction.ts, so the two functions are here and not in ./roles-wire.ts,
// which every page loads first.)

import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { methodName } from "../method-number";
import { type Checked, type Joined, ownerOf, sameActions } from "./consent";
import { whyNotHanded } from "./roles-submit";
import { numbered, packTransaction, sentBy } from "./transaction";

/** What a role's send is refused with where it is not what the door passed, or its list does not fit its actions. Reached by a fault only. */
export const NOT_THE_CHECKED = "what was to be sent is not what was checked";
/** What a role's send is refused with where an action's service or method has a number that spells no name. */
export const NOT_SPELLED = "in a role an action is sent only when its service and its method have a spelled name";

/** An action on the dock's wire: its service and its method BY NAME. */
type Action = { service: string; method: string; data: Uint8Array };
/** An action as the frame holds it: its service and its method BY NUMBER. */
type Numbered = { service: bigint; method: bigint; data: Uint8Array };
/** The transaction in the wire's form: what is read of it here. */
export type SentInRole = { actions: readonly Action[]; under?: string | undefined; joined?: readonly { service?: unknown; how?: unknown }[]; evidence?: unknown[] };
/** The transaction as the frame holds it (./consent.ts `HostTransaction`): what is read of it here. */
export type Sent = Omit<SentInRole, "actions"> & { actions: readonly Numbered[] };

/**
 * NUMBERS -> THE WIRE: `t` with each action's service and method as the NAME ITS NUMBER SPELLS; or why nothing of it
 * is handed over (`no`: `NOT_SPELLED`). A NAME IS A TEXT THAT `sendOfWire` NUMBERS BACK (the codec has one text for
 * a number, so back to the very number) AND THAT IS NOT THE NUMBER'S OWN DIGITS:
 *   a service   the codec numbers a literal name and nothing else: the `#` text of a number that is no name's, a
 *               numbered sub-account (`relay+255`) and no text at all are refused by it, and so here;
 *   a method    the codec reads a method's `#` text back as its number, so that text is refused here by its first
 *               character; no text at all (the number 0) is refused by the codec.
 */
export const wireOfSend = (t: Sent): SentInRole | { no: string } => {
    const actions: Action[] = [];
    for (const a of t.actions) {
        let name: Action;
        try {
            name = { service: accountName(a.service), method: methodName(a.method), data: a.data };
            numbered(name);
        } catch {
            return { no: NOT_SPELLED };
        }
        if (name.method.startsWith("#")) return { no: NOT_SPELLED };
        actions.push(name);
    }
    return { ...t, actions };
};

/**
 * THE WIRE -> NUMBERS: each action's service and method numbered (./transaction.ts `numbered`: the one codec); or
 * why not (`no`: a name that gives no number, in the codec's words).
 */
export const sendOfWire = (actions: readonly Action[]): Numbered[] | { no: string } => {
    try {
        return actions.map(numbered);
    } catch (e) {
        return { no: String((e as Error)?.message ?? e) };
    }
};
/** `by`: the app whose plugin added the action. `joined`: the apps other than the page's that added; none: the page's app's own send. */
export type Handed = { actions: (Action & { by: string })[]; joined: Joined[] };

/**
 * What of `t`, sent from a page of `page`, is handed to the dock; or why nothing is (`no`).
 * `passed`: the door's answer, asked about ALL the actions, as COPIES made here: the copies
 * that were asked about are the ones handed on, so nothing changes between the question and the hand-over.
 */
export const handedInRole = (t: SentInRole, page: string, passed: (actions: readonly Action[]) => boolean, owner: (service: string) => string = ownerOf): { no: string } | Handed => {
    const no = whyNotHanded(t);
    if (no) return { no };
    const all = t.actions.map((a) => ({ service: a.service, method: a.method, data: a.data.slice() }));
    const joined: Joined[] = [];
    for (const one of t.joined ?? []) {
        if (typeof one?.service !== "string" || typeof one.how !== "string") return { no: NOT_THE_CHECKED };
        joined.push({ service: one.service, how: one.how });
    }
    if (t.under !== undefined) joined.push({ service: t.under, how: "standing" });
    if (!passed(all)) return { no: NOT_THE_CHECKED };
    const actions = all.map((a) => ({ ...a, by: owner(a.service) }));
    const added = new Set(joined.map((j) => j.service));
    if (added.size !== joined.length || added.has(page)) return { no: NOT_THE_CHECKED };
    if (actions.some((a) => a.by !== page && !added.has(a.by))) return { no: NOT_THE_CHECKED };
    if (joined.some((j) => !actions.some((a) => a.by === j.service))) return { no: NOT_THE_CHECKED };
    return { actions, joined };
};

/**
 * THE DOOR'S ANSWER, as `handedInRole` asks it: whether `actions`, sent by `user`, are exactly the ones the door
 * checked (`checked`: what ./consent.ts `checkSubmit` answered for this very send). No answer at hand: nothing passed.
 */
export const passedBy =
    (checked: Checked | undefined, user: string) =>
    (actions: readonly Action[]): boolean => {
        if (!checked) return false;
        try {
            // (The names that are handed over, numbered again: what they pack to is what the door checked, or nothing is handed.)
            const sent = sendOfWire(actions);
            return !("no" in sent) && sameActions(packTransaction(sentBy(user, sent)), checked);
        } catch {
            return false;
        }
    };

/**
 * WHAT THE DOCK IS ASKED WITH for a send from a page of `page`, made by a plugin that was told `told`. `t`: the send
 * as the frame holds it, its actions by number.
 * Told no role: the dock is asked with nothing (it says whether a role is in use; where one is, the send is not
 * taken), and no action's name is asked for: a send that is not a role's goes by its numbers, as ever. Told a role:
 * the send in the wire's form (`wireOfSend`, called here and nowhere else), then what `handedInRole` hands of it,
 * held to the door's answer `checked`; or nothing, and why (`no`).
 */
export const forDock = (t: Sent, page: string, user: string, told: string | null | undefined, checked: Checked | undefined): Handed & { no: string | undefined } => {
    const not = whyNotHanded(t);
    if (!told || not) return { no: not, actions: [], joined: [] };
    const wire = wireOfSend(t);
    if ("no" in wire) return { no: wire.no, actions: [], joined: [] };
    const handed = handedInRole(wire, page, passedBy(checked, user));
    return "no" in handed ? { no: handed.no, actions: [], joined: [] } : { no: undefined, ...handed };
};
