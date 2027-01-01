import { getJson, networkFetchOptions, siblingUrl, throwIfError } from "@psibase/common-lib";

import { NAME_PATH, NAME_TYPE, networkNameOf, networkNameRequest } from "./branding-name";
import { loadBasic } from "./component-loading";
import {
    guestBearerFor,
    guestFetchOptions,
    isNetworkUrl,
    isSignInRequired,
    requestSignIn,
} from "./guest-session";
import { DownloadFailed } from "./errors";
import { notTaken } from "./host/not-taken";
import { notesOf } from "./host/signed-log";
import { keepFile } from "./plugin/file-cache";

export const wasmFromUrl = async (url: string, keep = false) => {
    // ONLY AT AN ADDRESS OF THIS NETWORK. What comes by this road is code this frame runs, and whoever asks by it
    // makes its address for a host of this network. For any other address NO REQUEST IS MADE: the file is not had,
    // and neither the account's token nor the guest's leaves the network by this road.
    if (!isNetworkUrl(url)) throw new DownloadFailed(url);
    let headers: [string, string][] = [];
    // An account's token when one is active, otherwise the guest's, so the
    // download is attributed to someone.
    const account = queryToken;
    const token = account ?? guestBearerFor(url);
    if (token) {
        headers = [["Authorization", `Bearer ${token}`]];
    }
    const res = await fetch(url, { headers });
    // THE NODE'S WORD THAT THE SIGN-IN IS NOT TAKEN (host/not-taken.ts): its sign on this answer, whatever the
    // status, or a 401 to a request that carried no token.
    const refused = notTaken(res, !!token);
    // UNDER AN ACCOUNT'S TOKEN an answer that carries the sign is no answer about the file, a 2xx too: a site's
    // stored file never carries it, so this one came from a server that is told who asks, and it was told
    // "nobody". WHERE NOBODY IS SIGNED IN (the guest's token, or none) the asker is nobody, and a 2xx is the file.
    if (!res.ok || (refused && !!account)) {
        // THE PAGE ABOVE IS ASKED FOR A SIGN-IN ONLY ON THE NODE'S WORD. The file's host is whatever service the
        // plugin is of: a 401 or a 403 with no sign, to a request that carried a token, is that answerer's own
        // word about its file, and takes nobody's tab to the sign-in page.
        if (refused) requestSignIn();
        throw new DownloadFailed(url);
    }
    const bytes = new Uint8Array(await res.arrayBuffer());
    // Kept for the next page load, under the version this answer named.
    if (keep) void keepFile(url, res.headers.get("ETag"), bytes);
    return bytes;
};

// One definition (host/origin.ts, which imports nothing): the scheme, the
// rest of the host and the port must be this document's own.
export { serviceFromOrigin } from "./host/origin";

export interface OriginationData {
    app: string | undefined;
    origin: string;
}

export interface QualifiedOriginationData extends OriginationData {
    app: string;
}

export function assert(
    condition: unknown,
    errorMessage: string,
): asserts condition {
    if (!condition) throw new Error(errorMessage);
}

let modulePromise: Promise<any>;

export const parser = (): Promise<any> => {
    if (!modulePromise) {
        const url = siblingUrl(
            null,
            "supervisor",
            "/common/component_parser.wasm",
        );
        modulePromise = wasmFromUrl(url)
            .then((bytes) => loadBasic(bytes, "component-parser.js"))
            .then(({ exports }) => exports);
    }
    return modulePromise;
};

let queryToken: string | undefined;
export const setQueryToken = (token: string | undefined) =>
    (queryToken = token);

export let chainId: string | undefined;
/** Asked of the node itself, never out of the browser's cache (`no-store`: host/chain-id.ts says why); the frame's notes of what it sends are told it. */
const getChainId = (): Promise<string> => {
    if (!chainId) {
        return getJson("/common/chainid", { cache: "no-store" }).then((id: string) => {
            chainId = id;
            notesOf(id);
            return id;
        });
    }
    return Promise.resolve(chainId);
};
export const chainIdPromise: Promise<string> = getChainId();

export let networkName: string | undefined;
/**
 * Whether this frame is under a page of the node's own (a host named `x-…`, such as the node's admin pages). No
 * chain account is ever entered there: branding, a chain service behind the identity gate, would refuse the
 * question, so it is not asked: the frame says at once what the node's refusal used to make it say.
 */
const underNodeOwnPage = (): boolean => {
    try {
        const above = window.location.ancestorOrigins;
        const top = above && above.length ? above[above.length - 1] : undefined;
        return !!top && new URL(top).hostname.split(".")[0].startsWith("x-");
    } catch {
        return false;
    }
};

const getNetworkName = (): Promise<string> => {
    if (!networkName && underNodeOwnPage()) {
        // As when the node refuses the question for lack of a session: the page is told at once that there is no
        // chain account here, so that what it asked of the supervisor fails now instead of waiting, and nothing more
        // is loaded for it (no plugin, no query). Without asking the node anything.
        requestSignIn();
        return Promise.reject(new Error("sign-in required: no chain account is entered on a page of the node's own"));
    }
    if (!networkName) {
        // ONE PREPARED QUERY at the branding service's `/pql` (./branding-name.ts), as the guest where there is one.
        // An answer that failed is the failure common-lib makes of it (its status, its body as the words), which is
        // what `isSignInRequired` reads below; a 200 that is no name fails in the one sentence this package has for it
        // (./host/no-name.ts).
        const url = siblingUrl(null, "branding", NAME_PATH);
        const guest = guestFetchOptions(url);
        return fetch(url, networkFetchOptions(url, { method: "POST", body: networkNameRequest() as BodyInit, ...guest, headers: { "Content-Type": NAME_TYPE, ...guest?.headers } }))
            .then(throwIfError)
            .then(async (res) => {
                networkName = networkNameOf(new Uint8Array(await res.arrayBuffer()));
                return networkName;
            })
            .catch((e) => {
                if (isSignInRequired(e)) requestSignIn();
                throw e;
            });
    }
    return Promise.resolve(networkName);
};
export const networkNamePromise: Promise<string> = getNetworkName();

export const isString = (value: any): value is string => {
    return typeof value === "string";
};

export const isEmbedded: boolean = (() => {
    try {
        return (
            window.top?.location.origin === siblingUrl(null, "supervisor", null)
        );
    } catch {
        return false;
    }
})();
