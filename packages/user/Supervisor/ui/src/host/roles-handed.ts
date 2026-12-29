// WHAT THE DOCK IS HANDED OF A TRANSACTION SENT WHILE A ROLE IS IN USE (./roles-submit.ts hands it on).
//
// The door (./consent.ts) passed the transaction as the person's. In a role nothing is signed here: the dock unwinds
// the actions, and the person approves them on the dock's sheet. So what the dock is handed IS what the person is
// asked about, and it is held to the door's answer:
//
//   the actions   the door's checked ones, byte for byte, all of them and no other (`passedBy`), BUT FOR A REFILL
//                 THE DOOR PASSED IN FRONT (`Checked.fuel`: the leading actions the door itself held to the pinned
//                 shape of a refill, for the billing app it read from the chain). Those are not handed on: they
//                 fill the PERSON's fuel for a send that now goes out as the role's, and the dock's own send as the
//                 person pays for itself. The count is the DOOR'S and no other: a count the send carries leaves
//                 nothing out;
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
// (Loaded with the door, where a send is handed on: ./consent.ts is not in a page's first load, and ./roles-submit.ts is.)

import { type Checked, type Joined, ownerOf, sameActions } from "./consent";
import { whyNotHanded } from "./roles-submit";
import { packTransaction } from "./transaction";

/** What a role's send is refused with where it is not what the door passed, or its list does not fit its actions. Reached by a fault only. */
export const NOT_THE_CHECKED = "what was to be sent is not what was checked";

type Action = { service: string; method: string; data: Uint8Array };
/** The transaction as the frame holds it (./consent.ts `HostTransaction`): what is read of it here. */
export type SentInRole = { actions: readonly Action[]; under?: string | undefined; joined?: readonly { service?: unknown; how?: unknown }[]; evidence?: unknown[] };
/** `by`: the app whose plugin added the action. `joined`: the apps other than the page's that added; none: the page's app's own send. */
export type Handed = { actions: (Action & { by: string })[]; joined: Joined[] };

/**
 * What of `t`, sent from a page of `page`, is handed to the dock; or why nothing is (`no`).
 * `passed`: the door's answer, asked about ALL the actions, as COPIES made here: the copies
 * that were asked about are the ones handed on, so nothing changes between the question and the hand-over.
 * `lead`: how many leading actions THE DOOR passed as a refill (`Checked.fuel`); they are asked about with the rest
 * and left out of what is handed. Not the send's own count, which is read nowhere here.
 */
export const handedInRole = (
    t: SentInRole,
    page: string,
    passed: (actions: readonly Action[]) => boolean,
    owner: (service: string) => string = ownerOf,
    lead = 0,
): { no: string } | Handed => {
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
    // (A refill leads a send that has actions of its own: a count that leaves none is no door's answer.)
    if (!Number.isInteger(lead) || lead < 0 || lead >= all.length) return { no: NOT_THE_CHECKED };
    const actions = all.slice(lead).map((a) => ({ ...a, by: owner(a.service) }));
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
            return sameActions(packTransaction(actions.map((a) => ({ sender: user, ...a }))), checked);
        } catch {
            return false;
        }
    };

/**
 * WHAT THE DOCK IS ASKED WITH for a send from a page of `page`, made by a plugin that was told `told`.
 * Told no role: the dock is asked with nothing (it says whether a role is in use; where one is, the send is not
 * taken). Told a role: what `handedInRole` hands, held to the door's answer `checked` (a refill it passed in front
 * left out, by ITS count); or nothing, and why (`no`).
 */
export const forDock = (t: SentInRole, page: string, user: string, told: string | null | undefined, checked: Checked | undefined): Handed & { no: string | undefined } => {
    if (!told) return { no: whyNotHanded(t), actions: [], joined: [] };
    const handed = handedInRole(t, page, passedBy(checked, user), ownerOf, checked?.fuel ?? 0);
    return "no" in handed ? { no: handed.no, actions: [], joined: [] } : { no: undefined, ...handed };
};
