import { requireDockForSubmit } from "../host/origin";
import { nodeAnswered } from "../host/acting";
import { PASSED_OVER_HEADER, passedOver } from "../host/passed-over";
import { noteAnswered, noteSending } from "../host/signed-log";
import { REFUSED, ROLES_HOOK, ROLES_HOST, type Rendered, type RolesAction, type Working, headline, plainLine, refusal, sitePath, whyNotPushed, withinRate } from "./roles-host";
import {
    QualifiedDynCallArgs,
    QualifiedFunctionCallArgs,
    QualifiedResourceCallArgs,
    assertTruthy,
    failedAnswer,
} from "@psibase/common-lib";

import {
    BridgeImports,
    HostInterface,
    HttpRequest,
    HttpResponse,
} from "../host-interface";
import { guestBearerFor, isNetworkUrl } from "../guest-session";
import { Supervisor } from "../supervisor";
import { siblingUrl } from "@psibase/common-lib";
import { carried, packUnsigned, whyNotAccepted } from "./roles-push";
import { chainId } from "../utils";
import { REFUSED_PUSH, RecoverableErrorPayload, isPush } from "./errors";
import { BLOCK_STAMP, keptServes, readAtLeast } from "../host/read-at-least";
import { PQL } from "../host/door";
import { CHECKERS_PATH } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { HEAD_PATH, Signing, askNode, whyNoHead } from "../host/signing-head";

/** The block an answer says it is of (0: it does not say). */
const stampOf = (answer: HttpResponse): number => Number(answer.headers.find((h) => h.key.toLowerCase() === BLOCK_STAMP.toLowerCase())?.value ?? 0);

function convert(
    headers: { key: string; value: string }[],
): Record<string, string> {
    const record: Record<string, string> = {};
    headers.forEach(({ key, value }) => {
        record[key] = value;
    });
    return record;
}

function convertBack(
    headers: Array<[string, string]>,
): { key: string; value: string }[] {
    return headers.map(([key, value]) => ({ key, value }));
}

enum storageDuration {
    persistent = 0,
    session = 1,
}

// This host interface is given to each serviceContext, but each is given a host interface
//   that injects the service's identity into calls back to the supervisor. Therefore, caller
//   identity is automatically managed and plugins may not self-report their identity.
// The same question asked again within a moment gets the same answer.
//
// Chain state changes at most once per block, so an answer is good for about
// a second by itself; and plugins ask the same thing over and over: a page
// that makes fifteen plugin calls looks up the current account's record
// fifteen times, one round trip each, one after another. Queries (GET,
// POST to a /graphql endpoint, which has no mutations here, and a prepared
// query POSTed to a /pql endpoint: `preparedQuery`) are remembered
// for a short time, per exact request including who is asking.
//
// Whatever this supervisor sends that is not a query (a transaction, a
// login) empties the memory and pauses it, so that a page that acts and then
// asks again is never shown what it saw before it acted.
const ANSWER_GOOD_FOR_MS = 2000;
const PAUSE_AFTER_WRITE_MS = 3000;

const answers = new Map<string, { at: number; response: HttpResponse }>();
let pausedUntil = 0;

/**
 * THE BYTES OF A PREPARED QUERY, where a request is one (gofractally/psibase#3275); undefined: it is not.
 * A prepared query is a POST to a path that ends in `/pql` that SAYS on the wire that its body is one
 * (`Content-Type: application/x-pql`, host/door.ts `PQL`: what the http plugin's `post-pql` sends, and nothing else of
 * a plugin's does) and whose body is bytes. It is a QUERY, as a POST to `/graphql` is: `/pql` answers and changes
 * nothing. BOTH MARKS ARE NEEDED: a POST to `/pql` under any other type (the http plugin's `post` says
 * `application/octet-stream` of a body of bytes) is not known to be a query, and stays what it was taken for.
 */
const preparedQuery = (req: HttpRequest, method: string, path: string): Uint8Array | undefined => {
    if (method !== "POST" || !path.endsWith("/pql") || !req.body || typeof req.body.val === "string") return undefined;
    const said = req.headers.find((h) => h.key.toLowerCase() === "content-type")?.value ?? "";
    return said.split(";")[0].trim().toLowerCase() === PQL ? req.body.val : undefined;
};

const queryCacheKey = (req: HttpRequest, uri: string): string | undefined => {
    const method = req.method.toString().toUpperCase();
    let path: string;
    try {
        path = new URL(uri).pathname;
    } catch {
        return undefined;
    }
    const auth = () =>
        req.headers.find((h) => h.key.toLowerCase() === "authorization")?.value ??
        guestBearerFor(req.uri) ??
        "";
    // A PREPARED QUERY IS KNOWN BY ITS BYTES, all of them (hex): two requests that differ in one byte are two
    // questions and never share an answer, and the same bytes asked by another are another's question (`auth`).
    const prepared = preparedQuery(req, method, path);
    if (prepared) return [method, uri, auth(), Array.from(prepared, (byte) => byte.toString(16).padStart(2, "0")).join("")].join("\n");
    const isQuery =
        method === "GET" || (method === "POST" && path.endsWith("/graphql"));
    if (!isQuery) return undefined;
    const body =
        req.body && typeof req.body.val === "string" ? req.body.val : req.body ? undefined : "";
    if (body === undefined) return undefined; // a binary body: not a query we know
    return [method, uri, auth(), body].join("\n");
};

/**
 * THE READINGS A TRANSACTION IS FORMED FROM (doc/consensus/claims.md, section 8; gofractally/psibase#3275): a GET of
 * one of these paths at an address of this network (any service's: every one answers them) is NEVER looked for in
 * the two memories of a plugin's queries (what the same request was answered a moment ago; the round before of a
 * call made again), and its answer enters neither. ONE LIST: each path with what answers it in their place.
 *   - THE CHAIN'S HEAD: the signing's own reading where a signing is in hand (Supervisor.headForSigning), once for
 *     the signing. With no signing in hand it is the ordinary query it was (a plugin may read the head to show a time).
 *   - WHICH CODE CHECKS A KEY: the node, now, every time. Its hash is read when the transaction is formed and never
 *     kept, by whoever forms it: a plugin's reading is held to that here, as the pages' is (common-lib checkers.ts).
 */
type OutsideMemory = HttpResponse | "the node" | undefined;
const OUTSIDE_MEMORY: readonly { path: string; answered(supervisor: Supervisor): OutsideMemory }[] = [
    // (`?.`: a supervisor that signs nothing.)
    { path: HEAD_PATH, answered: (supervisor) => supervisor.headForSigning?.() },
    { path: CHECKERS_PATH, answered: () => "the node" },
];
/** The entry of that list a request is a GET of, at an address of this network; undefined: none. */
const outsideMemory = (req: HttpRequest) => {
    if (req.method.toString().toUpperCase() !== "GET" || !isNetworkUrl(req.uri)) return undefined;
    try {
        const { pathname } = new URL(req.uri, window.location.href);
        return OUTSIDE_MEMORY.find((one) => one.path === pathname);
    } catch {
        return undefined;
    }
};

const recentAnswer = (key: string): HttpResponse | undefined => {
    const now = Date.now();
    if (now < pausedUntil) return undefined;
    const kept = answers.get(key);
    if (!kept) return undefined;
    if (now - kept.at > ANSWER_GOOD_FOR_MS) {
        answers.delete(key);
        return undefined;
    }
    return { ...kept.response, headers: [...kept.response.headers] };
};

const keepAnswer = (key: string, response: HttpResponse) => {
    if (Date.now() < pausedUntil) return;
    if (answers.size > 200) answers.clear();
    answers.set(key, { at: Date.now(), response });
};

// A call that is made again from the start (supervisor.ts `lockedEntry`:
// the vault was asked for something part way) is given the answers its
// queries had the first time, in the order it asked them. Without this a
// transaction built again would refer to a later block than the one that
// was signed. Only queries; whatever the call sends is sent again.
let lastRound: Map<string, HttpResponse[]> | undefined;
let thisRound: Map<string, HttpResponse[]> | undefined;

/** Starts a round of one call: `again` if the call is being made again. */
export const beginQueryRound = (again: boolean) => {
    lastRound = again ? thisRound : undefined;
    thisRound = new Map();
};
export const endQueryRounds = () => {
    lastRound = thisRound = undefined;
};
/** Whether a call's query answers are being kept for its rounds (for tests of who drops them). */
export const queryRoundsOpen = (): boolean => thisRound !== undefined || lastRound !== undefined;

// What the plugins write to their storage during a round is kept aside and
// written when the round is over: if the round is cut off to ask the vault
// something, the call is made again from the start, and what the plugins
// wrote the first time must not be there a second time (an amount counted
// twice). A round that ends, well or with an error, writes as before.
let roundWrites: Map<Storage, Map<string, string | null>> | undefined;

/** Starts keeping the plugins' writes aside. */
export const beginRoundWrites = () => {
    roundWrites = new Map();
};
/** The round is over: what was written is written. */
export const commitRoundWrites = () => {
    for (const [storage, writes] of roundWrites ?? []) {
        for (const [key, value] of writes) {
            if (value === null) storage.removeItem(key);
            else storage.setItem(key, value);
        }
    }
    roundWrites = undefined;
};
/** The round is to be made again: nothing of it was written. */
export const abandonRoundWrites = () => {
    roundWrites = undefined;
};

const copyOf = (response: HttpResponse): HttpResponse => ({ ...response, headers: [...response.headers] });

/** What an answer's body is handed to a plugin as, by the answer's Content-Type; undefined: a type no plugin is handed. */
const bodyTagOf = (contentType: string): "json" | "text" | "bytes" | undefined => {
    const ct = contentType.toLowerCase();
    if (ct.includes("application/json")) return "json";
    if (ct.startsWith("text/")) return "text";
    if (ct.includes("application/octet-stream") || ct.includes("application/zip") || ct.includes("application/wasm")) return "bytes";
    return undefined;
};

const forgetAnswers = () => {
    answers.clear();
    pausedUntil = Date.now() + PAUSE_AFTER_WRITE_MS;
};

/**
 * The node told this supervisor that something changed on the chain: an
 * event it relays to a page. What is remembered may be older than that,
 * and the page is about to ask again because of it, so the memory is
 * emptied and paused as after a write of this supervisor's own. (It is
 * paused and not only emptied: an event is sent when its transaction runs,
 * and what a query answers changes when the block is done, so the page's
 * first read may come too soon and its next must reach the node too.)
 */
export const chainMoved = () => forgetAnswers();

export class PluginHost implements HostInterface {
    private supervisor: Supervisor;

    public bridge: BridgeImports;
    public roles = this.rolesImports();
    /** `push-pre-approved`: each page's pushes, by when (the per-page bound). */
    private rolesPushes = new Map<string, number[]>();

    constructor(supervisor: Supervisor) {
        this.supervisor = supervisor;
        this.bridge = this.privilegedPluginImports();
    }

    private recoverableError(message: string): RecoverableErrorPayload {
        return {
            code: 0,
            producer: {
                service: "host",
                plugin: "client",
            },
            message,
        };
    }

    // Classifies the response body from the response's Content-Type header.
    private getBodyTagFromContentType(
        contentType: string,
    ): "json" | "text" | "bytes" {
        const tag = bodyTagOf(contentType);
        if (tag) return tag;
        throw this.recoverableError(
            `Unsupported content type in response: ${contentType}`,
        );
    }

    // Where host:db's records are (persistent: localStorage) and how a value is
    // written (standard base64, `dbSet`) are mirrored by the read-only reader
    // host/token-reader.ts: change both or neither.
    private getStorage(duration: number): Storage {
        return duration === storageDuration.session
            ? sessionStorage
            : localStorage;
    }

    private binaryStringToBytes(data: string): Uint8Array {
        const bytes = new Uint8Array(data.length);
        for (let i = 0; i < data.length; i++) {
            bytes[i] = data.charCodeAt(i) & 0xff;
        }
        return bytes;
    }

    // A synchronous web request.
    // This allows the plugin to make http queries.
    // It is a typescript-ified version of the wasip2 browser http shim
    //    from BytecodeAlliance's JCO project.
    private sendRequest(
        req: HttpRequest,
        withCredentials: boolean = false,
    ): HttpResponse {
        // A client plugin's transaction is being signed: what leaves is what was checked, or nothing (Supervisor.hostSubmit).
        this.supervisor.checkOutgoing(req);
        if (isPush(req) && !this.supervisor.sendingFor?.() && !this.supervisor.takeFinishingPush?.())
            throw Error("Send a checked client transaction or ask Home with dock.submitSigned.");
        // A READING A TRANSACTION IS FORMED FROM (`OUTSIDE_MEMORY`: the chain's head with a signing in hand, which
        // code checks a key): answered by what the list says and by NOTHING ELSE. It is not looked for in either
        // memory below and it enters neither. Any other request, and the head with no signing in hand
        // (`undefined`), is the ordinary query it was.
        const outside = outsideMemory(req)?.answered(this.supervisor);
        if (outside === "the node") return this.sendRequestNow(req, withCredentials);
        if (outside) return outside;
        const cacheKey = queryCacheKey(req, req.uri);
        if (cacheKey && thisRound) {
            // The same question at the same place in a call made again.
            const asked = thisRound.get(cacheKey) ?? [];
            thisRound.set(cacheKey, asked);
            const before = lastRound?.get(cacheKey)?.[asked.length];
            if (before) {
                asked.push(before);
                return copyOf(before);
            }
        }
        const remember = (response: HttpResponse) => {
            if (cacheKey && thisRound) thisRound.get(cacheKey)!.push(copyOf(response));
            return response;
        };
        // (A QUERY OF A CALL THAT READS BECAUSE OF AN EVENT, Supervisor.readAtLeast: never answered from what is
        // remembered, and the node is told the block it must be of or after. host/read-at-least.ts.)
        const atLeast = cacheKey ? this.supervisor.readAtLeast : undefined;
        if (cacheKey) {
            const kept = recentAnswer(cacheKey);
            if (kept && keptServes(atLeast, stampOf(kept))) return remember(kept);
        } else {
            // Anything that is not a query may change what queries answer.
            forgetAnswers();
        }
        const response = readAtLeast(
            atLeast,
            (headers) => this.sendRequestNow(req, withCredentials, headers),
            stampOf,
        );
        // A client plugin's transaction was pushed: the block the node says it is in (Supervisor.hostSubmit).
        this.supervisor.pushAnswered(req, response);
        // The key store set an app's session: the sign-in pages' record gets its line, where the record this frame
        // sees is one it writes (Supervisor.sessionAnswered; host/session-line.ts). (`?.`: a supervisor that keeps
        // no such record.)
        this.supervisor.sessionAnswered?.(req, response);
        if (cacheKey && response.status === 200) keepAnswer(cacheKey, response);
        return remember(response);
    }

    private sendRequestNow(
        req: HttpRequest,
        withCredentials: boolean = false,
        more: Record<string, string> = {},
    ): HttpResponse {
        // (WHETHER THE NODE ANSWERED THIS REQUEST AT ALL is noted for the call it is made in: host/acting.ts `nodeAnswered`.)
        let status: number | undefined;
        try {
            const xhr = new XMLHttpRequest();
            xhr.open(
                req.method.toString(),
                req.uri,
                false,
            );
            // To another host of this network, the visitor's billing cookie
            // goes along, so the request is attributable even when no token
            // is attached. The app answering is not told who the visitor is.
            xhr.withCredentials =
                withCredentials ||
                (isNetworkUrl(req.uri) &&
                    !new URL(req.uri).hostname.startsWith("x-"));

            // Sync XHR cannot use responseType=arraybuffer. Always read the
            // response as a binary-safe string so every byte survives, then
            // interpret it based on the response Content-Type below.
            xhr.overrideMimeType("text/plain; charset=x-user-defined");

            const requestHeaders = new Headers(convert(req.headers));
            for (const [name, value] of Object.entries(more)) requestHeaders.set(name, value);
            // THE PLUGIN'S OWN `Authorization`, read before the page's own is put on a request that has none: what the
            // node says of THAT token is the supervisor's to hear (below, `tokenPassedOver`).
            const own = requestHeaders.get("authorization");
            // A request with no account token is made on the guest's behalf.
            if (!requestHeaders.has("authorization")) {
                const guestToken = guestBearerFor(req.uri);
                if (guestToken) {
                    requestHeaders.set("authorization", `Bearer ${guestToken}`);
                }
            }
            for (const [name, value] of requestHeaders.entries()) {
                if (name !== "user-agent" && name !== "host") {
                    xhr.setRequestHeader(name, value);
                }
            }
            // (A transaction is written down before it leaves, and with what is answered: host/signed-log.ts. Nothing of
            // the log may stop a push: `?.` is for a supervisor that cannot say whom it signs for.)
            const sent = isPush(req) ? noteSending(req.body?.val, { path: "plugin", app: this.supervisor.parentOrigination?.app, ...this.supervisor.sendingFor?.() }, req.uri) : undefined;
            xhr.send(
                req.body && req.body.val.length > 0
                    ? (req.body.val as string)
                    : null,
            );
            status = xhr.status;
            // THE NODE PASSED THE PLUGIN'S OWN TOKEN OVER (host/passed-over.ts: the node's sign on the answer, WHATEVER
            // ITS STATUS: a 401 where nobody else pays, a 200 at a door that answers everybody; gofractally/psibase#3440):
            // one word to the supervisor, with the `Authorization` the plugin set. Only of a request to a host of this
            // network, and only of a token the plugin set itself: a request the page's own session was put on is the
            // page's. A 401 or 403 with no sign is the service's own word, and nothing is said of it. Said before
            // anything of the answer is read that could fail; the plugin is handed the answer as ever. (`?.`: nobody
            // listens outside the one call that does.)
            if (own !== null && isNetworkUrl(req.uri) && passedOver(xhr.getResponseHeader(PASSED_OVER_HEADER))) this.supervisor.tokenPassedOver?.(own);
            const raw = xhr.responseText;
            const bytes =
                raw == null || raw === ""
                    ? undefined
                    : this.binaryStringToBytes(raw);
            noteAnswered(sent, xhr.status, bytes);
            const decodeText = (b: Uint8Array) => new TextDecoder().decode(b);

            if (xhr.status >= 400) {
                if (bytes) {
                    console.error(decodeText(bytes));
                }
            }
            if (xhr.status === 500) {
                // A PUSH THE NODE REFUSED: its answer, as the node sent it,
                // under the code `REFUSED_PUSH`. The legacy `transact`
                // plugin, which made the push, reads who refused, which
                // action, the bytes and the words out of it (the Rust
                // library's reader) and hands them back typed (`finish-tx`).
                if (isPush(req) && bytes) {
                    throw {
                        ...this.recoverableError(decodeText(bytes)),
                        code: REFUSED_PUSH,
                    };
                }
                // ANY OTHER REQUEST WHOSE RUN FAILED (a query): the node's
                // answer is the refusal too, or from an older node the
                // words as text. The plugin is given the plain words
                // (common-lib refusal.ts).
                throw this.recoverableError(
                    `Http request error: ${bytes ? failedAnswer(500, bytes).words : "No response body"}`,
                );
            }
            const headers: Array<[string, string]> = [];
            xhr.getAllResponseHeaders()
                .trim()
                .split(/[\r\n]+/)
                .forEach((line) => {
                    const parts = line.split(": ");
                    const key = parts.shift();
                    assertTruthy(key, "Malformed http response headers");
                    const value = parts.join(": ");
                    headers.push([key, value]);
                });
            if (!bytes) {
                // AN ANSWER OF NO BYTES IS AN ANSWER: a 2xx whose content type says bytes and whose body is empty
                // is handed as ZERO BYTES, not as no body (a packed list with no entry is no bytes at all, and a
                // reader of bytes that is handed no body takes it for a failure). Any other empty body is no body,
                // as it was: of text or JSON, of a type no plugin is handed or of no type (never an error here:
                // there is nothing of that type to hand on), and of any status that is not 2xx (the node said nothing).
                const answeredBytes =
                    xhr.status >= 200 &&
                    xhr.status < 300 &&
                    bodyTagOf(xhr.getResponseHeader("content-type") || "") === "bytes";
                return {
                    status: xhr.status,
                    headers: convertBack(headers),
                    body: answeredBytes ? { tag: "bytes", val: new Uint8Array(0) } : null,
                };
            }

            const contentType = xhr.getResponseHeader("content-type") || "";
            const tag = this.getBodyTagFromContentType(contentType);

            return {
                status: xhr.status,
                headers: convertBack(headers),
                body: {
                    tag,
                    val: tag === "bytes" ? bytes : decodeText(bytes),
                },
            };
        } catch (err: any) {
            if (
                `message` in err &&
                err.code !== REFUSED_PUSH &&
                !err.message.includes("Http request error")
            ) {
                throw this.recoverableError(
                    `Http request error: ${err.message}`,
                );
            }

            throw err;
        } finally {
            if (!nodeAnswered(status)) this.supervisor.requestUnanswered?.();
        }
    }

    private dbGet(duration: number, key: string): Uint8Array | null {
        const storage = this.getStorage(duration);
        const written = roundWrites?.get(storage);
        const storedValue = written?.has(key) ? written.get(key)! : storage.getItem(key);
        if (storedValue === null) {
            return null;
        }
        return Uint8Array.fromBase64(storedValue);
    }

    private dbSet(duration: number, key: string, value: Uint8Array): void {
        const storage = this.getStorage(duration);
        const base64Value = value.toBase64();
        if (roundWrites) this.aside(storage).set(key, base64Value);
        else storage.setItem(key, base64Value);
    }

    private dbRemove(duration: number, key: string): void {
        const storage = this.getStorage(duration);
        if (roundWrites) this.aside(storage).set(key, null);
        else storage.removeItem(key);
    }

    private aside(storage: Storage): Map<string, string | null> {
        let writes = roundWrites!.get(storage);
        if (!writes) roundWrites!.set(storage, (writes = new Map()));
        return writes;
    }

    private privilegedPluginImports(): BridgeImports {
        return {
            "supervisor:bridge/intf": {
                sendRequest: (req, withCredentials) =>
                    this.sendRequest(req, withCredentials),
                serviceStack: () => this.supervisor.getServiceStack(),
                getRootDomain: () => this.supervisor.getRootDomain(),
                getChainId: () => {
                    assertTruthy(chainId, "Chain ID not initialized");
                    return chainId;
                },
                sign: (msg, publicKey) => this.supervisor.sign(msg, publicKey),
                signExplicit: (msg, privateKey) =>
                    this.supervisor.signExplicit(msg, privateKey),
                importKey: (privateKey) =>
                    this.supervisor.importKey(privateKey),
                importKeyTransient: (privateKey) =>
                    this.supervisor.importKeyTransient(privateKey),
                deleteKey: (publicKey) => this.supervisor.deleteKey(publicKey),
                getClientKey: () => this.supervisor.getClientKey(),
                vaultCall: (request) => this.supervisor.vaultCall(request),
            },
            "supervisor:bridge/database": {
                get: (duration, key) => this.dbGet(duration, key),
                set: (duration, key, value) => this.dbSet(duration, key, value),
                remove: (duration, key) => this.dbRemove(duration, key),
            },
            "supervisor:bridge/prompt": {
                requestPrompt: () => this.supervisor.requestPrompt(),
            },
        };
    }

    /**
     * `supervisor:roles/host` (plugin/roles-host.ts; agents/app/notes/roles/auth-plugin-contract.wit): the host's
     * calls for auth plugins. A plugin that is asked here must be loaded already (the host loads nothing in the
     * middle of a call): one that is not is answered for by the host's plain line, or "none".
     */
    private rolesImports(): HostInterface["roles"] {
        const hook = (service: string, method: string, params: unknown[]) =>
            this.supervisor.call({ service, plugin: "plugin", intf: ROLES_HOOK, method, params: params as any[] });
        /** The auth service of an account as the chain says it NOW; undefined: none, or it could not be asked. */
        const authServiceOf = (account: string): string | undefined => {
            try {
                const said = this.supervisor.call({ service: "accounts", plugin: "query", intf: "api", method: "get-account", params: [account] });
                const service = said?.authService ?? said?.["auth-service"];
                return typeof service === "string" && service ? service : undefined;
            } catch {
                return undefined;
            }
        };
        return {
            [ROLES_HOST]: {
                renderAction: (action: RolesAction): Rendered => {
                    // (Asked only of a plugin that is loaded and exports the hook, known from its own list of exports.)
                    if (!this.supervisor.rolesHookExported(action.service, "render")) return plainLine(action);
                    try {
                        const said = hook(action.service, "render", [action]);
                        return { headline: headline(said?.headline) || plainLine(action).headline, detail: sitePath(said?.detail) };
                    } catch {
                        return plainLine(action);
                    }
                },
                workingOn: (account: string, action: RolesAction): Working => {
                    const none: Working = { state: "none", headline: "", link: undefined };
                    const service = authServiceOf(account);
                    if (!service || !this.supervisor.rolesHookExported(service, "working-on")) return none;
                    try {
                        const said = hook(service, "working-on", [account, action]);
                        const state = said?.state;
                        return state === "deciding" || state === "sent" || state === "declined" ? { state, headline: headline(said?.headline), link: sitePath(said?.link) } : none;
                    } catch {
                        return none;
                    }
                },
                vaultHolds: (_keys: unknown[]): number => {
                    throw refusal(REFUSED.notBuilt, "vault-holds: the vault cannot be asked which keys it holds yet");
                },
                pushPreApproved: (sender: string, method: string, packedArgs: Uint8Array): void => {
                    let stack: string[] = [];
                    try {
                        stack = this.supervisor.getServiceStack();
                    } catch {
                        stack = [];
                    }
                    // THE CALLER IS WHO THE HOST'S OWN STACK SAYS IS RUNNING: the service of the action is that, never an argument.
                    const caller = stack[stack.length - 1];
                    const page = stack[0];
                    const no = whyNotPushed({
                        caller,
                        pageCall: stack.length > 0,
                        actions: caller ? [{ sender, service: caller, method }] : [],
                        authServiceOfSender: authServiceOf(sender),
                        claims: 0,
                        withinRate: page === undefined ? false : withinRate(this.rolesPushes, page, Date.now()),
                    });
                    if (no) throw no;
                    requireDockForSubmit(this.supervisor.parentOrigination?.origin ?? "");
                    if (!caller) throw refusal(REFUSED.outsideCall, "only inside a call that a page began");
                    // THE BYTES: one action, no claim, no proof. The vault is not asked. (Synchronous, as every call of a plugin's is.)
                    const got = (uri: string, body?: Uint8Array): { status: number; text: string } => {
                        try {
                            const xhr = new XMLHttpRequest();
                            xhr.open(body ? "POST" : "GET", uri, false);
                            if (body) {
                                xhr.setRequestHeader("Content-Type", "application/octet-stream");
                                xhr.setRequestHeader("Accept", "application/json");
                            }
                            xhr.send(body ? new Blob([body as BlobPart]) : null);
                            return { status: xhr.status, text: xhr.responseText ?? "" };
                        } catch (e) {
                            return { status: 0, text: String((e as Error)?.message ?? e) };
                        }
                    };
                    let packed: Uint8Array;
                    try {
                        // THE CHAIN'S HEAD, READ NOW (doc/consensus/claims.md, section 8): after every bound above
                        // has passed, by a request of its own, out of nothing remembered; and the transaction is
                        // built for that one reading. Where it gave no head, nothing is sent.
                        const read = new Signing(() => askNode(siblingUrl(null, "transact", HEAD_PATH)), Date.now).head();
                        if (read.is !== "head") throw new Error(whyNoHead(read, "nothing was sent"));
                        packed = packUnsigned({ sender, service: caller, method, data: packedArgs }, read.head);
                    } catch (e) {
                        throw refusal(REFUSED.node, String((e as Error)?.message ?? e).slice(0, 200));
                    }
                    // BOUND 3, ON THE BYTES THAT LEAVE: no claim and no proof.
                    let extra: number;
                    try {
                        extra = carried(packed);
                    } catch {
                        extra = -1;
                    }
                    if (extra !== 0) throw refusal(REFUSED.claims, "it is sent with no claim and no proof");
                    // (A client plugin's transaction is being signed in this frame: what leaves then is that one, or nothing.)
                    const uri = siblingUrl(null, "transact", "/push_transaction?wait_for=block");
                    this.supervisor.checkOutgoing({ uri, body: { tag: "bytes", val: packed } } as unknown as HttpRequest);
                    forgetAnswers();
                    const sent = noteSending(packed, { path: "pre-approved", app: page }, uri);
                    const answer = got(uri, packed);
                    noteAnswered(sent, answer.status, answer.text);
                    // BOUND 5: accepted, or refused with the node's words (they name the check that failed, not the service's reason).
                    const why = whyNotAccepted(answer.status, answer.text);
                    if (why !== undefined) throw refusal(REFUSED.node, why);
                },
            },
        };
    }

    // Args arrive in canonical WIT kebab-case from loader.ts.
    syncCall(args: QualifiedFunctionCallArgs) {
        return this.supervisor.call(args);
    }

    syncCallDyn(args: QualifiedDynCallArgs) {
        return this.supervisor.callDyn(args);
    }

    syncCallResource(args: QualifiedResourceCallArgs) {
        return this.supervisor.callResource(args);
    }
}
