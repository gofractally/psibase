// A SHOW OF STORED ACTIONS AT THIS HOST: what is this host's own of it. An app that keeps other apps' actions for
// later cannot say what one of them does; its plugin hands them to the client, and the broker hands this host one
// packed record of the host call `show` (`HostCall.packed`): for each of them a TICKET, the app the action belongs to
// and whether that app says what its stored actions are. Nothing of a stored action's own bytes is in the record, and
// nothing of one is read in this directory.
//
// THE RECORD'S READER AND THE NAME OF A SHOW FRAME'S CHANNEL ARE NOT HERE: the dock reads the same record and writes
// that name, so each is stated once for both pages, in packages/shared-ui/lib/show-record.ts (`showOf`, `ticketOf`,
// `ticketOfChannel`; held to the broker's own cases by ../shared-ui/show-record.test.ts). Here: which request of this
// host's a show's root names, why a show is not taken, and this host's numbers for the pages that have some shown.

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
