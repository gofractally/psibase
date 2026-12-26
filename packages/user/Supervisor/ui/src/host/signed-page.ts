// WHAT A CONTEXT'S PASSES FOR PROOFS ARE MADE WITH (./signed-proofs.ts `setProofsPage`), for the two contexts that
// ask a node: a `/host.html` document (frame.ts) and a host's worker (worker.ts). Each sends the request ITSELF
// (./signed-transport.ts), as the session of who is signed in there, for the rows the passes chose. Nothing here is
// reached by a page or a plugin: no message asks for a proof, names a transaction to ask about, or starts a pass.
//
// A `/host.html` DOCUMENT (`documentProofs`). Who is signed in on it CHANGES within its life: a page of the frame
// is entered as an account after it opened its channel, and again when the account in front changes or signs out
// (frame.ts `enter`, `changed`). So:
//   - WHO THE PASSES ASK AS is the account a page was last entered as, for as long as a page of the frame that is
//     open is still entered as it. No such page: nobody, and nothing is asked. A pass under way stops before its
//     next request when that is no longer the account it began as (`askProofs`).
//   - THE TOKEN is read when a request is sent, through a page that is entered as that account, as the frame reads
//     it for the account's other requests. It is the signed-in ACCOUNT's own: never a guest's, never a role's.
//   - ONE PASS THAT NO NOTICE STARTS, each time a page is entered as an account OTHER than the one the last such
//     pass of this document was started for: the first entering, and each change of who is in front. Further
//     channels entered as the same account start none (Home opens many), and neither does a sign-out. So a person
//     who comes back has their rows asked about, and nothing a page does starts a pass: opening a channel enters as
//     the same account. (A page that loads its frame again makes a new document, and so one pass: what that asks
//     about is bounded by each row's wait, which is kept with the row.)
//
// A HOST'S WORKER (`workerProofs`): one for a user and a chain, so who is signed in there never changes; a guest's
// asks nothing. Its passes are started by the host's event socket alone (host.ts: the node's fork notice, and a
// connection that was lost and speaks again). In a document that has its host in itself (no worker), that host's
// notices reach the document's own passes: there is one set of them for a context.
import type { AskDeps } from "./signed-proofs";
import { askSoon, setProofsPage } from "./signed-proofs";
import type { SignedStore } from "./signed-rows";
import { askForProof } from "./signed-transport";

/** What this reads of a page of the frame (frame.ts `Page`). */
export type EnteredPage = { closed: boolean; host?: unknown; user?: string; origin: string };

/** A page of the frame that is open, on a host, and entered as `account`. */
const pageOf = (pages: Iterable<EnteredPage>, account: string): EnteredPage | undefined => {
    for (const page of pages) if (!page.closed && page.host && page.user === account) return page;
    return undefined;
};

export type DocumentProofs = {
    /** The frame's pages, as they are now. */
    pages(): Iterable<EnteredPage>;
    /** This network's chain id. */
    chain(): Promise<string>;
    store: Pick<SignedStore, "list" | "put">;
    /** `account`'s token as the key store has it now, for the page at `origin` (frame.ts `tokenOf`); none: undefined. */
    token(origin: string, account: string): Promise<string | undefined>;
    /** The address of the node's `/tx_proof`, on the `transact` host. */
    url: string;
    /** What makes the request (default: `fetch`). */
    send?: typeof fetch;
};

/**
 * Sets what this document's passes are made with (`install`), ONCE, and gives what the frame calls each time a
 * page is entered as an account: it starts one pass (`start`) when that account is another than the one the last
 * such pass was started for. Nobody (a sign-out) starts none.
 */
export const documentProofs = (deps: DocumentProofs, install: (asks: AskDeps) => void = setProofsPage, start: () => unknown = askSoon): ((account: string | undefined) => void) => {
    let last: string | undefined;
    install({
        chain: deps.chain,
        store: deps.store,
        account: () => (last !== undefined && pageOf(deps.pages(), last) ? last : undefined),
        ask: async (packed, account) => {
            const page = pageOf(deps.pages(), account);
            // (No page is entered as the account any more: there is no session to ask as.)
            if (!page) return { failed: "session" };
            return askForProof(deps.url, await deps.token(page.origin, account).catch(() => undefined), packed, deps.send);
        },
    });
    return (account) => {
        if (!account || account === last) return;
        last = account;
        void start();
    };
};

export type WorkerProofs = {
    /** Whom the worker's host runs as; "": a guest. */
    user: string;
    /** This network's chain id. */
    chain: string;
    store: Pick<SignedStore, "list" | "put">;
    /** The user's token as it is now (deps.ts `Environment.token`). */
    token(): string | undefined;
    /** The address of the node's `/tx_proof`, on the `transact` host. */
    url: string;
    send?: typeof fetch;
};

/** What a worker's passes are made with: as its user, with the user's token as it is when a request is sent. A guest: nobody, and nothing is asked. */
export const workerProofs = (deps: WorkerProofs): AskDeps => ({
    chain: async () => deps.chain,
    store: deps.store,
    account: () => deps.user || undefined,
    // (Only as its user: a guest's token, and a token for anybody else's rows, is sent nowhere from here.)
    ask: async (packed, account) => (deps.user && account === deps.user ? askForProof(deps.url, deps.token(), packed, deps.send) : { failed: "session" }),
});
