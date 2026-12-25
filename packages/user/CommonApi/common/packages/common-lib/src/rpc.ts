import hashJs from "hash.js";

import {
    privateStringToKeyPair,
    publicKeyPairToDER,
    signDigest,
} from "./key-conversions";
import { type Refusal, failedResponse, readRefusal, refusalWords } from "./refusal";
import { type SigningHead, budgetFor } from "./tapos";
import { whatAKeySigns } from "./transaction-bytes";
import { requireVerifierFor } from "./verifier";

import { fetchAtLeast, isQuery } from "./read-floor";

export class RPCError extends Error {
    trace: any;
    /**
     * Set when the answer was a refusal (status 500: a pushed transaction
     * that was refused, or a query whose run failed): who refused, which
     * top-level action if any, and the bytes (refusal.ts). The message is
     * then what a person is shown: the plain words.
     */
    refusal?: Refusal;
    /** The status of the answer that failed, where there was an answer. */
    status?: number;

    constructor(message: any, trace?: any) {
        super(message);
        this.trace = trace;
    }
}

export type ChangeHistoryPayload = {
    pathname: string;
    search: string;
    hash: string;
};

export interface GetClaimParams {
    service: string;
    sender: string;
    method: string;
    params: any;
}

export type Claim = {
    service: string;
    rawData: string; // hex bytes
};

export type WrappedClaim = {
    claim: Claim;
    pubkey: string; // Public key string
};

export type MessageMetadata = {
    sender: string;
};

/**
 * Constructs a URL for a sibling service .
 *
 * @param baseUrl - The base URL to use. If null or undefined, uses the current window location.
 * @param subDomain - The subdomain (service name) to target. If null or undefined, no subdomain is added.
 * @param path - The path to append to the URL. If null or undefined, no path is added.
 * @returns A complete URL string pointing to the specified sibling service.
 */
export function siblingUrl(
    baseUrl?: string | null,
    subDomain?: string | null,
    path?: string | null,
): string {
    const currentUrl = new URL(baseUrl || window.location.href);
    const hostnameParts = currentUrl.hostname.split(".");
    hostnameParts.shift();

    if (subDomain) {
        hostnameParts.unshift(subDomain);
    }
    currentUrl.hostname = hostnameParts.join(".");
    const computedPath = path ? `/${path.replace(/^\/+/, "")}` : ``;
    return currentUrl.origin + computedPath;
}

const parentHost = (host: string) => host.split(".").slice(1).join(".");
const hostLabel = (host: string) => host.split(".")[0];

// The hosts a page may ask directly besides its own: the supervisor, which
// every app embeds, and the node's own services (their names begin "x-").
// Pages of those hosts may in turn ask any app's host.
const askedDirectly = (label: string) =>
    label === "supervisor" || label.startsWith("x-");

/**
 * The address at which this page asks another service of this network for
 * something: through this page's own host,
 * `https://<this app>.<root>/proxy/<service>/<path>`
 * (gofractally/psibase#2328).
 *
 * A request made straight to another app's host carries that host's session
 * or none, so it would be charged to the wrong account, and the node refuses
 * it. Asked through its own host, the request is this app's user's, and the
 * service that answers is told which app it came through.
 *
 * Use it for what a page loads from another service: queries, images,
 * files. A link the visitor follows to another app is `siblingUrl`.
 *
 * Returned unchanged in meaning (the service's own host) for the supervisor
 * and the node's own services, which are asked directly, and on their pages.
 */
export function proxyUrl(service: string, path?: string | null): string {
    const computedPath = path ? `/${path.replace(/^\/+/, "")}` : ``;
    if (
        typeof window === "undefined" ||
        askedDirectly(service) ||
        askedDirectly(hostLabel(window.location.hostname)) ||
        hostLabel(window.location.hostname) === service
    ) {
        return siblingUrl(null, service, path);
    }
    return `${window.location.origin}/proxy/${service}${computedPath}`;
}

/**
 * `url` as this page must ask for it: unchanged, or through this page's own
 * host when it names another app's host on this network (see `proxyUrl`).
 */
export function throughOwnHost(url: string): string {
    try {
        const target = new URL(url, window.location.href);
        if (target.origin === window.location.origin) return url;
        const own = window.location.hostname;
        if (
            parentHost(target.hostname) === "" ||
            parentHost(target.hostname) !== parentHost(own) ||
            target.port !== window.location.port ||
            askedDirectly(hostLabel(target.hostname)) ||
            askedDirectly(hostLabel(own))
        ) {
            return url;
        }
        return `${window.location.origin}/proxy/${hostLabel(target.hostname)}${target.pathname}${target.search}`;
    } catch {
        return url;
    }
}

/**
 * Fetch options for a request to another host of this network.
 *
 * A node may require every request to be attributable. The visitor's
 * billing cookie is only sent to another host when asked for, so requests
 * to sibling hosts ask. The app that answers is not told who the visitor
 * is; the cookie only says who to bill.
 */
export function networkFetchOptions(
    url: string,
    options: RequestInit = {},
): RequestInit {
    if (options.credentials !== undefined) return options;
    try {
        const target = new URL(url, window.location.href);
        if (target.origin === window.location.origin) return options;
        const parent = (host: string) => host.split(".").slice(1).join(".");
        // Node-local x- services are not billed and answer for themselves.
        if (
            parent(target.hostname) !== "" &&
            parent(target.hostname) === parent(window.location.hostname) &&
            !target.hostname.startsWith("x-")
        ) {
            return { ...options, credentials: "include" };
        }
    } catch {
        // Not a URL this page can resolve; leave the request as it is.
    }
    return options;
}

// Pages make cross-app requests in many places, most of them plain fetch
// calls. Rather than depend on each one remembering, every fetch from a
// page that loads this library gets the same treatment.
if (
    typeof window !== "undefined" &&
    typeof window.fetch === "function" &&
    !(window as unknown as { __psibaseFetch?: boolean }).__psibaseFetch
) {
    (window as unknown as { __psibaseFetch?: boolean }).__psibaseFetch = true;
    const nativeFetch = window.fetch.bind(window);
    window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
        // A Request object carries its own credentials mode; leave it.
        if (typeof input === "string" || input instanceof URL) {
            // What a page asks of another app's host goes through its own.
            const url = throughOwnHost(String(input));
            const options = networkFetchOptions(url, init ?? {});
            // A QUERY IS NOT ANSWERED FROM BEFORE WHAT THE PAGE WAS TOLD (read-floor.ts): with no floor, exactly as it was.
            return isQuery(url, options) ? fetchAtLeast((asked) => nativeFetch(url, asked), options) : nativeFetch(url, options);
        }
        return nativeFetch(input, init);
    };
}

/**
 * The response, or for one that is not ok an RPCError. Its message is what
 * the answer said, for a person: of a refusal (status 500: the run of the
 * service that was to answer failed; refusal.ts) the plain words, with the
 * refusal on the error as `refusal`; of any other failed answer (a
 * service's own error, with its own status) the body as it is. `status` is
 * the answer's.
 */
export async function throwIfError(response: Response) {
    if (!response.ok) {
        const said = await failedResponse(response);
        const error = new RPCError(said.words);
        error.refusal = said.refusal;
        error.status = response.status;
        throw error;
    }
    return response;
}

export async function get(url: string, options = {}) {
    url = throughOwnHost(url);
    const res = await fetch(
        url,
        networkFetchOptions(url, { ...options, method: "GET" }),
    );
    return throwIfError(res);
}

export async function getText(url: string) {
    const res = await get(url);
    return res.text();
}

export async function getJson<T = any>(
    url: string,
    options?: RequestInit,
): Promise<T> {
    const res = await get(url, {
        ...options,
        headers: { Accept: "application/json", ...options?.headers },
    });
    return res.json();
}

export async function getArrayBuffer(url: string) {
    const res = await get(url);
    return res.arrayBuffer();
}

export async function postText(url: string, text: string) {
    return throwIfError(
        await fetch(
            url,
            networkFetchOptions(url, {
            method: "POST",
            headers: {
                "Content-Type": "text",
            },
            body: text,
            }),
        ),
    );
}

export async function postGraphQL(
    url: string,
    graphql: string,
    options?: RequestInit,
) {
    return throwIfError(
        await fetch(
            url,
            networkFetchOptions(url, {
            method: "POST",
            body: graphql,
            ...options,
            headers: {
                "Content-Type": "application/graphql",
                ...options?.headers,
            },
            }),
        ),
    );
}

export async function postJson(url: string, json: any, options?: RequestInit) {
    return throwIfError(
        await fetch(
            url,
            networkFetchOptions(url, {
            method: "POST",
            body: JSON.stringify(json),
            ...options,
            headers: {
                "Content-Type": "application/json",
                ...options?.headers,
            },
            }),
        ),
    );
}

export async function postArrayBuffer(url: string, arrayBuffer: any) {
    return throwIfError(
        await fetch(
            url,
            networkFetchOptions(url, {
            method: "POST",
            headers: {
                "Content-Type": "application/octet-stream",
            },
            body: arrayBuffer,
            }),
        ),
    );
}

export async function postTextGetJson(url: string, text: string) {
    const res = await postText(url, text);
    return res.json();
}

export async function postGraphQLGetJson<GqlResponse>(
    url: string,
    graphQL: string,
    options?: RequestInit,
): Promise<GqlResponse> {
    const res = await postGraphQL(url, graphQL, options);
    return res.json();
}

export async function postJsonGetJson(
    url: string,
    json: any,
    options?: RequestInit,
) {
    const res = await postJson(url, json, options);
    return res.json();
}

export async function postJsonGetText(url: string, json: any) {
    const res = await postJson(url, json);
    return res.text();
}

export async function postJsonGetArrayBuffer(url: string, json: any) {
    const res = await postJson(url, json);
    return res.arrayBuffer();
}

export async function postArrayBufferGetJson(url: string, arrayBuffer: any) {
    const res = await postArrayBuffer(url, arrayBuffer);
    return res.json();
}

export async function packAction(baseUrl: string, action: any) {
    let { sender, service, method, data, rawData } = action;
    if (!rawData) {
        rawData = uint8ArrayToHex(
            new Uint8Array(
                await postJsonGetArrayBuffer(
                    await siblingUrl(
                        baseUrl,
                        service,
                        "/pack_action/" + method,
                    ),
                    data,
                ),
            ),
        );
    }
    return { sender, service, method, rawData };
}

export async function packActions(baseUrl: string, actions: any[]) {
    return await Promise.all(
        actions.map((action) => packAction(baseUrl, action)),
    );
}

export async function packTransaction(baseUrl: string, transaction: any) {
    return await postJsonGetArrayBuffer(
        baseUrl.replace(/\/+$/, "") + "/common/pack/Transaction",
        {
            ...transaction,
            actions: await packActions(baseUrl, transaction.actions),
        },
    );
}

export async function packAndDigestTransaction(
    baseUrl: string,
    transaction: any,
) {
    const packedBytes = new Uint8Array(
        await packTransaction(baseUrl, transaction),
    );
    const digest = new (hashJs as any).sha256().update(packedBytes).digest();
    return { transactionHex: uint8ArrayToHex(packedBytes), digest };
}

export async function packSignedTransaction(
    baseUrl: string,
    signedTransaction: any,
) {
    // The `transaction` member is the transaction object itself (its
    // actions packed), not the hex of its packed bytes.
    return await postJsonGetArrayBuffer(
        baseUrl.replace(/\/+$/, "") + "/common/pack/SignedTransaction",
        {
            ...signedTransaction,
            transaction: {
                ...signedTransaction.transaction,
                actions: await packActions(
                    baseUrl,
                    signedTransaction.transaction.actions,
                ),
            },
        },
    );
}

/**
 * The error for a push the node refused: `body` is the answer's JSON
 * (status 500), or the `refusal` object of a reply whose trial failed
 * (status 200): one object, one reader (refusal.ts). The message is
 * the service's own words, or the node's (`refusalWords`); `refusal`
 * has the rest. What is not that object is an error saying so.
 */
export function refusedPush(body: string | object): RPCError {
    let refusal: Refusal;
    try {
        refusal = readRefusal(body);
    } catch (e) {
        return new RPCError(`The node refused the transaction, and its answer could not be read: ${(e as Error).message}`);
    }
    const error = new RPCError(refusalWords(refusal));
    error.refusal = refusal;
    return error;
}

/**
 * The node's reply to a push once the transaction is accepted
 * (packages/system/Transact/PUSH-LEVELS.md). `outcome` is "ok" when `level`
 * was reached; otherwise `level` was not reached and `error` says why.
 */
export type PushReply = {
    level: "none" | "speculative" | "block" | "final";
    outcome: string;
    id?: string;
    /** speculative: the head the trial ran against */
    head?: { number: number; id: string } | null;
    /** block, final: the block the transaction is in */
    block?: { number: number; id: string } | null;
    trace?: any;
    error?: string | null;
    /**
     * A failed trial: the refusal, the same object a push answered with
     * status 500 has as its body (refusal.ts, `refusalOfReply`).
     * Absent otherwise.
     */
    refusal?: unknown;
};

/**
 * Pushes a packed signed transaction and waits until a block containing it
 * is published (`wait_for=block`), so that a query made next reads it; a
 * transaction whose trial fails is answered at once. Returns the reply:
 * `block.number` is the block to read at or after, `trace` is what block
 * production saw. Throws an RPCError when the transaction is not in a
 * block: for one the node refused (status 500, or a failed trial: status
 * 200 and a reply with `refusal`) it carries the `refusal` (who refused,
 * which action, the bytes) and its message is what a person is shown; for
 * one that was accepted and then not applied it carries the reply's
 * trace. Whenever there is a reply it is on the error as `reply`.
 */
export async function pushPackedSignedTransactionToBlock(
    baseUrl: string,
    packed: any,
): Promise<PushReply> {
    const url = siblingUrl(baseUrl, "transact", "/push_transaction?wait_for=block");
    const response = await fetch(
        url,
        networkFetchOptions(url, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: packed,
        }),
    );
    if (response.status === 500) throw refusedPush(await response.text());
    const reply: PushReply = await (await throwIfError(response)).json();
    if (reply.outcome !== "ok") {
        const error =
            reply.refusal === undefined || reply.refusal === null
                ? new RPCError(reply.error || "The transaction was not applied.", reply.trace)
                : refusedPush(reply.refusal);
        error.trace ??= reply.trace;
        (error as any).reply = reply;
        throw error;
    }
    return reply;
}

export async function packAndPushSignedTransactionToBlock(
    baseUrl: string,
    signedTransaction: any,
) {
    return await pushPackedSignedTransactionToBlock(
        baseUrl,
        await packSignedTransaction(baseUrl, signedTransaction),
    );
}

/**
 * Signs `transaction` with `privateKeys` FOR `head` (doc/consensus/claims.md,
 * section 8): the signing head the caller read once, after the person said
 * yes, and built the header's time or sequence from (tapos.ts `fetchHead`,
 * `hashTapos`, `sequencedTapos`). The header's index and budget are the
 * head's, written here: the block it names is the head's, and the budget
 * covers one signature for each key. Each key signs the hash for that
 * block's id and the transaction's id (transaction-bytes.ts
 * `whatAKeySigns`), never the bare id. Throws, and signs nothing, where the
 * chain's limit does not cover the signatures and where the packed header
 * does not name the head's block.
 */
export async function signTransaction(
    baseUrl: string,
    transaction: any,
    privateKeys: string[],
    head: SigningHead,
) {
    const keys = (privateKeys || []).map((k) => {
        if (typeof k === "string") return privateStringToKeyPair(k);
        else return k;
    });
    const claims = keys.map((k) => {
        const der = publicKeyPairToDER(k);
        return {
            service: requireVerifierFor(der),
            rawData: uint8ArrayToHex(der),
        };
    });
    // (Stated before anything is packed: a limit that does not cover the signatures ends it here.)
    const claimBudget = budgetFor(head, keys.length);
    // The signed transaction holds the transaction object; what is signed
    // is the hash for the head's block and the id of its packed bytes.
    transaction = {
        ...transaction,
        tapos: { ...transaction.tapos, refBlockIndex: head.refBlockIndex, claimBudget },
        actions: await packActions(baseUrl, transaction.actions),
        claims,
    };
    const packed = new Uint8Array(await packTransaction(baseUrl, transaction));
    const { signedHash } = await whatAKeySigns(packed, head);
    const proofs = keys.map((k) => uint8ArrayToHex(signDigest(k, Array.from(signedHash))));
    const result = { transaction, proofs };
    return result;
}

/**
 * Description: Signs and pushes a transaction object to the baseUrl endpoint
 *
 * @param {String} baseUrl - The URL endpoint to which to push the signed transaction
 * @param {Object} transaction - A JSON object that follows the transaction schema to define a collection of actions to execute
 * @param {Array} privateKeys - An array of strings that represent private keys used to sign this transaction
 * @param {Object} head - The signing head the transaction's header was built from (`fetchHead`), read once for this signing
 */
export async function signAndPushTransactionToBlock(
    baseUrl: string,
    transaction: any,
    privateKeys: string[],
    head: SigningHead,
) {
    try {
        // (A KEY NEVER GOES TO A LOG: the transaction is said, the keys are not.)
        console.log("Signing transaction...", {
            baseUrl,
            transaction,
        });
        const signedTransaction = await signTransaction(
            baseUrl,
            transaction,
            privateKeys,
            head,
        );
        console.log("Successfully signed transaction", { signedTransaction });

        try {
            console.log("Pushing transaction...");
            const pushedTransaction = await packAndPushSignedTransactionToBlock(
                baseUrl,
                signedTransaction,
            );
            console.log("Transaction pushed!", { pushedTransaction });
            return pushedTransaction;
        } catch (e: any) {
            console.error("Failed pushing transaction", e);
            throw new Error(e);
        }
    } catch (e: any) {
        console.error("Failed signing transaction", e);
        throw new Error(e);
    }
}

export function uint8ArrayToHex(data: Uint8Array) {
    let result = "";
    for (const x of data) result += ("00" + x.toString(16)).slice(-2);
    return result.toUpperCase();
}

export function hexToUint8Array(hex: string) {
    if (typeof hex !== "string")
        throw new Error("Expected string containing hex digits");
    if (hex.length % 2) throw new Error("Odd number of hex digits");
    const l = hex.length / 2;
    const result = new Uint8Array(l);
    for (let i = 0; i < l; ++i) {
        const x = parseInt(hex.substring(i * 2, i * 2 + 2), 16);
        if (Number.isNaN(x)) throw new Error("Expected hex string");
        result[i] = x;
    }
    return result;
}

export const ErrorCodes = {
    invalidResource: 404,
    serverError: 500,
};

export const ErrorMessages = [
    {
        code: ErrorCodes.invalidResource,
        message: "Error 404: Resource not found",
    },
    {
        code: ErrorCodes.serverError,
        message: "Error 500: Server error, possibly incorrect transaction data",
    },
];
