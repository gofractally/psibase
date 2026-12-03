// A REQUEST of a vault frame that keeps its storage apart under an app's
// pages, for the vault's own page to answer with a grant (enter/
// transport.ts). ONE module for both frames that make one:
//
// - the frame in the node's entering page (enter/frame.ts), on the way into
//   an app for a visitor who is not signed in there;
// - the signing frame (frame.ts, in its worker), when a page of the app the
//   visitor IS signed in to asks for a signature or a key and nothing of the
//   account is kept there (never placed, dropped, or cleared by the
//   browser): its "no key" answer carries the request, Supervisor has the
//   app's page send the visitor to the sign-in page with it, and the answer
//   comes back through the entering page exactly as on a first entry.
//
// Either way the one-time private half is kept HERE, in this partition's
// storage, as a key the browser will not export, under one id: the frame
// that takes the answer (the entering page's, on return) is of the same
// partition and finds it, whichever of the two made it. A newer request
// replaces an older one that was never answered.
import * as store from "../store";
import { MAX_HELD, encodeRequest, heldTag, newRequestKey } from "./transport";

/** The one-time key of a request that is on its way, kept until its answer comes back. */
export interface Pending {
    id: "enter-key";
    privateKey: CryptoKey;
    publicHalf: Uint8Array;
    nonce: Uint8Array;
    at: number;
}

/**
 * A new one-time key, kept here, and the request that carries its public
 * half. `held`: the accounts whose grants this frame holds for the app whose
 * pages it is under, the one placed last first; the request carries a tag
 * for each (transport.ts), and no name.
 */
export const newRequest = async (shared: boolean, held: string[] = []): Promise<string> => {
    const made = await newRequestKey();
    await store.putRecord({ id: "enter-key", ...made, at: Date.now() } satisfies Pending);
    const tags = await Promise.all(held.slice(0, MAX_HELD).map((account) => heldTag(made.nonce, account)));
    return encodeRequest({ ...made, shared, held: tags });
};

export const pendingRequest = () => store.getRecord<Pending>("enter-key");
export const dropPending = () => store.deleteRecord("enter-key");

/** For a "no key" answer: a request, or nothing where one cannot be made (the answer is "no key" all the same). */
export const requestForNoKey = async (): Promise<string | undefined> => {
    try {
        return await newRequest(false);
    } catch {
        return undefined;
    }
};
