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
