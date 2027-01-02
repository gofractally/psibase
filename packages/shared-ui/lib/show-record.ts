// A SHOW OF STORED ACTIONS, AS TWO PAGES READ IT: the one packed record the
// broker hands a host for the host call `show`
// (rust/psibase_broker/src/show.rs `Show`), and the name of the channel of a
// frame that shows one of those actions.
//
// WHAT IT IS FOR. An app that keeps other apps' actions for later cannot say
// what one of them does; its plugin hands them to the client, and the broker
// hands the host, for each of them, a TICKET, the app the action belongs to
// and whether that app says what its stored actions are. Nothing of a stored
// action's own bytes is in the record.
//
// WHY IT IS HERE. The Supervisor's host takes the record from the broker and
// hands it on, bytes as they came, to the page that draws under the app that
// asked; that page reads it again, puts up a frame for a stored action and
// names the frame's channel, and the host reads that name. So the record and
// the name are each one rule with two users, and each is stated here once.
//
// The record is held to the broker's own cases,
// rust/psibase_broker/tests/data/packed-show-record.json
// (packages/user/Supervisor/ui/src/shared-ui/show-record.test.ts). It is read
// STRICTLY, by the codec's own rule: bytes that are not one such record are
// an error, and so is a record that holds a member not known here (a broker
// and the pages of its host are built together).
//
// THE CODEC IS IMPORTED HERE: a page that takes this file takes the codec's
// types with it. A page that does not take this file is given nothing by it.
import { bool, list, record, u64 } from "../../../external/psio/js/src/types";

const ShowItem = record("ShowItem", { ticket: u64, app: u64, says: bool });
const Show = record("Show", { root: u64, items: list(ShowItem) });

/**
 * One stored action of a show. `ticket`: the number the call that shows it
 * is entered under; the broker's own, given once in one host's run. Every
 * host numbers its tickets from 1, so a ticket's number is one host's. `app`:
 * the NUMBER of the account of the app the action belongs to. `says`: that
 * app's plugin has the method by which an app says what a stored action is.
 */
export type ShowItem = { ticket: bigint; app: bigint; says: boolean };
/**
 * A show: `root` is the `request` of the page's call at the root of the
 * chain that asked, and `items` are in the show's order.
 */
export type Show = { root: bigint; items: ShowItem[] };

/**
 * The packed record of a host call `show`, read strictly. Throws, in the
 * codec's words, on bytes that are not one and on a record with a member
 * that is not known here.
 */
export const showOf = (packed: Uint8Array): Show => {
    const show = Show.decode(packed, { rejectUnknown: true });
    return { root: show.root, items: show.items.map((item) => ({ ticket: item.ticket, app: item.app, says: item.says })) };
};

/**
 * How the channel of a frame that shows one stored action is named: this,
 * and then the ticket's number.
 */
export const SHOW_CHANNEL = "show/";

/**
 * A ticket's number as text: the decimal digits of a whole number of 64 bits
 * from 1 on, with no nought in front. Undefined: anything else.
 */
export const ticketOf = (digits: unknown): bigint | undefined => {
    if (typeof digits !== "string" || !/^[1-9][0-9]{0,19}$/.test(digits)) return undefined;
    const ticket = BigInt(digits);
    return ticket < 1n << 64n ? ticket : undefined;
};

/**
 * THE TICKET A CHANNEL'S NAME SAYS. Undefined: the name is no show frame's
 * (it does not begin as one). Null: it begins as one and says no ticket:
 * such a name is nobody's, and nothing is opened for it.
 */
export const ticketOfChannel = (name: string): bigint | null | undefined => (name.startsWith(SHOW_CHANNEL) ? (ticketOf(name.slice(SHOW_CHANNEL.length)) ?? null) : undefined);
