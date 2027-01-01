// A SHOW OF STORED ACTIONS AS THE BROKER HANDS IT TO THIS HOST: the one packed record of the host call `show`
// (rust/psibase_broker/src/show.rs `Show`; `HostCall.packed`). An app that keeps other apps' actions for later
// cannot say what one of them does; its plugin hands them to the client, and the broker hands this host, for each
// of them, a TICKET, the app the action belongs to and whether that app says what its stored actions are. Nothing
// of a stored action's own bytes is in the record, and nothing of one is read in this directory.
//
// The record is held to the broker's own cases, rust/psibase_broker/tests/data/packed-show-record.json
// (show.test.ts). It is read STRICTLY, by the codec's own rule: bytes that are not one such record are an error, and
// so is a record that holds a member this host does not know (a broker and its host are built together).
import { bool, list, record, u64 } from "../../../../../../external/psio/js/src/index";

const ShowItem = record("ShowItem", { ticket: u64, app: u64, says: bool });
const Show = record("Show", { root: u64, items: list(ShowItem) });

/**
 * One stored action of a show. `ticket`: the number the call that shows it is entered under (`Broker.callTicket`);
 * the broker's own, never used twice. `app`: the NUMBER of the account of the app the action belongs to. `says`:
 * that app's plugin has the method by which an app says what a stored action is.
 */
export type ShowItem = { ticket: bigint; app: bigint; says: boolean };
/** A show: `root` is the `request` of the page's call at the root of the chain that asked, and `items` are in the show's order. */
export type Show = { root: bigint; items: ShowItem[] };

/** The packed record of a host call `show`, read strictly. Throws, in the codec's words, on bytes that are not one and on a record with a member that is not known here. */
export const showOf = (packed: Uint8Array): Show => {
    const show = Show.decode(packed, { rejectUnknown: true });
    return { root: show.root, items: show.items.map((item) => ({ ticket: item.ticket, app: item.app, says: item.says })) };
};

/**
 * THE PAGE'S REQUEST THAT A SHOW NAMES AS ITS ROOT, as this host counts its requests. Undefined: a root past what a
 * number holds exactly, which is no request this host numbered (and is not rounded to one that it did).
 */
export const requestOf = (root: bigint): number | undefined => (root <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(root) : undefined);

/**
 * WHY A SHOW IS NOT TAKEN BY THIS HOST: what is shown goes under the page that asked, and only the dock puts
 * something under a page. So a show is taken for a page of the app that the dock carries, and for nothing else: not
 * for a page at its own address, not for the dock's own channel to the app's plugin, and not where the page that
 * asked is gone.
 */
export const SHOWN_ONLY_INSIDE_HOME = "show: stored actions are shown only for an app that is open inside Home";

/** How the dock names the channel of a frame that shows one stored action: this, and then the ticket's number. */
export const SHOW_CHANNEL = "show/";

/** A ticket's number as text: the decimal digits of a whole number of 64 bits from 1 on, with no nought in front. Undefined: anything else. */
export const ticketOf = (digits: unknown): bigint | undefined => {
    if (typeof digits !== "string" || !/^[1-9][0-9]{0,19}$/.test(digits)) return undefined;
    const ticket = BigInt(digits);
    return ticket < 1n << 64n ? ticket : undefined;
};

/**
 * THE TICKET A CHANNEL'S NAME SAYS. Undefined: the name is no show frame's (it does not begin as one). Null: it
 * begins as one and says no ticket: such a name is nobody's, and nothing is opened for it.
 */
export const ticketOfChannel = (name: string): bigint | null | undefined => (name.startsWith(SHOW_CHANNEL) ? (ticketOf(name.slice(SHOW_CHANNEL.length)) ?? null) : undefined);

/**
 * WHERE SHOWS ARE TAKEN: this host's own number for each page that has stored actions shown under it, which is what
 * the broker keeps a show's tickets by (`Broker.showTaken`, `Broker.placeGone`). A page has ONE number, from its
 * first show until it goes, so its next show ends the one before; no two pages have the same, and a number is
 * given once.
 */
export class Places<Page> {
    private last = 0;
    private numbers = new Map<Page, number>();
    /** The page's number: the one it has, or the next. */
    of(page: Page): number {
        let number = this.numbers.get(page);
        if (number === undefined) this.numbers.set(page, (number = ++this.last));
        return number;
    }
    /** The page is gone: the number it had, where it had one. It has none from here on. */
    gone(page: Page): number | undefined {
        const number = this.numbers.get(page);
        this.numbers.delete(page);
        return number;
    }
}
