// "REVIEW": where what waits in a shared account is described by its own service, and approved.
//
// The "New shared account" page shows a NOTICE of what waits (who proposed, N of M) and takes no approval: a person
// does not approve on the strength of a line the proposer wrote. The account's own page does: the first page of
// this same site (packages/system/AuthSig/ui/site/main.js, which auth-multi's site is drawn by), which shows each
// proposal as its action's own service describes it, with what an approver must know before approving, and has
// Approve. Its address is the one its own links use and the plugin names (client-plugin `page_of(account,
// "waiting")`):
//
//     /#/<account>/waiting
//
// GOING THERE IS ASKED OF THE DOCK (`dock.go`): a framed page loads no other address in its frame by itself, the
// dock loads it in this app's place. On a page of its own the same call is the address. A refusal is the dock's
// sentence, for the person.
import { dock } from "@psibase/common-lib";

/** The address, on this site, of what waits in `account`. */
export const waitingPage = (account: string): string => `/#/${account}/waiting`;

/** Goes there, in place of this page. Rejects, with a sentence for the person, when it was not opened. */
export const openWaiting = (account: string, go: (to: string) => Promise<void> = (to) => dock.go(to)): Promise<void> => go(waitingPage(account));
