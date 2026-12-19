// "REVIEW": where what waits in a shared account is described in full, and approved.
//
// The "New shared account" page shows a NOTICE of what waits (who proposed, N of M) and takes no approval: a person
// does not approve on the strength of a line the proposer wrote. The account's own page does: the first page of
// this same site (packages/system/AuthSig/ui/site/main.js, which auth-multi's site is drawn by). A proposal has a
// page of its own there, which says in full what it would do, worked out from its actions themselves, with what an
// approver must know before approving, and has Approve. A notice is of ONE proposal, so Review opens THAT
// proposal's page, not the list it is in. Its address is the one the account's page uses for it and the plugin
// names (client-plugin, a proposal's page):
//
//     /#/<account>/waiting/<proposal>
//
// GOING THERE IS ASKED OF THE DOCK (`dock.go`): a framed page loads no other address in its frame by itself, the
// dock loads it in this app's place. On a page of its own the same call is the address. A refusal is the dock's
// sentence, for the person.
import { dock } from "@psibase/common-lib";

/** The address, on this site, of the proposal `id` that waits in `account`. */
export const proposalPage = (account: string, id: number): string => `/#/${account}/waiting/${id}`;

/** Goes there, in place of this page. Rejects, with a sentence for the person, when it was not opened. */
export const openProposal = (account: string, id: number, go: (to: string) => Promise<void> = (to) => dock.go(to)): Promise<void> => go(proposalPage(account, id));
