// A REQUEST TO A HOST OUTSIDE THIS NETWORK (gofractally/psibase#2456;
// ../../../OUTSIDE-HOSTS.md is the contract). A plugin has no network of its
// own: it asks the host (`outside`), the host checks the user's list
// (outside-store.ts) and, in a browser, hands the request through the
// `/host.html` frame of the page that asked to that frame's child
// `/outside.html` (../outside-frame.ts), the ONE page of the supervisor's
// whose policy allows `https:`. This file is what that page runs, and the
// rules of a request that both hosts keep (clpsi: rust/clpsi/src/outside.rs).
//
// WHAT A REQUEST IS: `https://<host><path>`, GET or POST, with a content type
// for its body and NOTHING ELSE of ours: no cookie, no Authorization, no
// header of this network, no referrer. (A browser adds `Origin`: the outside
// host learns which network the user came from. That cannot be withheld.)
// A redirect is not followed. The answer is its status, its content type
// and at most `OUTSIDE_CAP` bytes; more is a refusal, not a cut. The whole
// exchange has `OUTSIDE_TIMEOUT_MS`.
import { failure } from "./failure";

/** The most an answer may be. */
export const OUTSIDE_CAP = 1 << 20;
/** The most a request's body may be. */
export const OUTSIDE_BODY_CAP = 1 << 20;
export const OUTSIDE_TIMEOUT_MS = 20_000;
/** The kind of the failure for a host that is not on the user's list. */
export const NOT_ALLOWED = "not-allowed";

export type OutsideRequest = { host: string; method: string; path: string; contentType: string; body: Uint8Array };
export type OutsideResponse = { status: number; contentType: string; body: Uint8Array };

const LABEL = "[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?";
const HOST = new RegExp(`^${LABEL}(?:\\.${LABEL})+(?::[0-9]{1,5})?$`);

/**
 * Why `host` is not a host a list can hold, if it is not: a DNS name of two
 * labels or more, in lower case, with an optional port. No IP literal (a name
 * whose last label is a number), no user, no path. It is matched exactly as
 * written: `a.example` is not `example`, and `example:443` is not `example`.
 */
export const hostFault = (host: unknown): string | undefined => {
    if (typeof host !== "string" || host.length > 259 || !HOST.test(host)) return "an outside host is a domain name in lower case, with an optional port";
    const [name, port] = host.split(":");
    if (name.length > 253) return "an outside host is a domain name in lower case, with an optional port";
    if (/^[0-9]+$/.test(name.slice(name.lastIndexOf(".") + 1))) return "an outside host is named, not numbered";
    if (port !== undefined && (Number(port) < 1 || Number(port) > 65535 || String(Number(port)) !== port)) return "that is not a port";
    return undefined;
};

/** Why the request is not one this host makes, if it is not. */
export const requestFault = (request: OutsideRequest): string | undefined => {
    const fault = hostFault(request.host);
    if (fault) return fault;
    if (request.method !== "GET" && request.method !== "POST") return "an outside request is a GET or a POST";
    // (No fragment, no backslash, nothing a URL parser would drop or read as something else.)
    if (typeof request.path !== "string" || !/^\/[\x21-\x7e]*$/.test(request.path) || /[#\\]/.test(request.path) || request.path.length > 4096)
        return "an outside request's path begins with / and has no fragment";
    if (request.method === "GET" && (request.body.length > 0 || request.contentType !== "")) return "a GET has no body";
    if (request.body.length > OUTSIDE_BODY_CAP) return `an outside request's body is at most ${OUTSIDE_BODY_CAP} bytes`;
    if (!/^[\x20-\x7e]{0,200}$/.test(request.contentType)) return "that is not a content type";
    let url: URL;
    try {
        url = new URL(`https://${request.host}${request.path}`);
    } catch {
        return "that is not an address";
    }
    const [name, port = ""] = request.host.split(":");
    // (What the parser read is what was asked: no user, no other host. Port 443 is the scheme's own.)
    if (url.protocol !== "https:" || url.username || url.password || url.hostname !== name || url.port !== (port === "443" ? "" : port))
        return "that is not an address of that host";
    return undefined;
};

export type OutsideEnv = {
    fetch: typeof fetch;
    setTimeout(run: () => void, ms: number): unknown;
    clearTimeout(handle: unknown): void;
};

const refused = (text: string) => new Error(failure("host", text));

/**
 * Makes the request. Rejects with a failure of the kind `host` for whatever
 * is not an answer: a redirect, more than the cap, the time, no connection
 * (which is also what a browser gives for a host that does not allow this
 * origin to read its answer).
 */
export const fetchOutside = async (
    request: OutsideRequest,
    env: OutsideEnv = { fetch: (...a) => fetch(...a), setTimeout: (r, ms) => setTimeout(r, ms), clearTimeout: (h) => clearTimeout(h as number) },
): Promise<OutsideResponse> => {
    const fault = requestFault(request);
    if (fault) throw refused(fault);
    const abort = new AbortController();
    let late = false;
    const timer = env.setTimeout(() => {
        late = true;
        abort.abort();
    }, OUTSIDE_TIMEOUT_MS);
    try {
        const post = request.method === "POST";
        const res = await env.fetch(`https://${request.host}${request.path}`, {
            method: request.method,
            // The ONLY header of ours, and only with a body.
            headers: post && request.contentType ? { "Content-Type": request.contentType } : {},
            ...(post ? { body: request.body as BodyInit } : {}),
            mode: "cors",
            credentials: "omit",
            redirect: "manual",
            referrerPolicy: "no-referrer",
            cache: "no-store",
            signal: abort.signal,
        });
        if (res.type === "opaqueredirect" || (res.status >= 300 && res.status < 400 && res.headers.has("Location"))) {
            abort.abort();
            throw refused(`${request.host} redirected: a redirect is not followed`);
        }
        const tooMuch = () => refused(`${request.host} answered more than ${OUTSIDE_CAP} bytes`);
        if (Number(res.headers.get("Content-Length") ?? 0) > OUTSIDE_CAP) {
            abort.abort();
            throw tooMuch();
        }
        const parts: Uint8Array[] = [];
        let size = 0;
        const reader = res.body?.getReader();
        while (reader) {
            const { done, value } = await reader.read();
            if (done) break;
            size += value.length;
            if (size > OUTSIDE_CAP) {
                abort.abort();
                throw tooMuch();
            }
            parts.push(value);
        }
        const body = new Uint8Array(size);
        let at = 0;
        for (const part of parts) {
            body.set(part, at);
            at += part.length;
        }
        return { status: res.status, contentType: (res.headers.get("Content-Type") ?? "").slice(0, 200), body };
    } catch (e) {
        const text = String((e as Error)?.message ?? e);
        if (text.startsWith("host: ")) throw e;
        if (late) throw refused(`${request.host} did not answer in ${OUTSIDE_TIMEOUT_MS / 1000} seconds`);
        throw refused(`${request.host} could not be reached, or does not let this network read its answer`);
    } finally {
        env.clearTimeout(timer);
    }
};

/**
 * What `/outside.html` does with one request it is handed (../outside-frame.ts): it reads the user's list
 * ITSELF (`has`) and makes the request only for a host that is on it, whoever asked.
 */
export const outsideIfAllowed = async (
    who: { chain: string; user: string; app: string; via: string },
    request: OutsideRequest,
    has: (chain: string, user: string, app: string, via: string, host: string) => Promise<boolean>,
    env?: OutsideEnv,
): Promise<OutsideResponse> => {
    const fault = requestFault(request);
    if (fault) throw refused(fault);
    if (!who.user || !(await has(who.chain, who.user, who.app, who.via, request.host)))
        throw new Error(failure(NOT_ALLOWED, `${allowanceText(who.app, who.via, request.host, "may not contact")}: it is not on your list of outside hosts`));
    return fetchOutside(request, env);
};

/** "Bridge may contact H", or "Bridge, through Relay, may contact H": how the list and a refusal say one allowance. */
export const allowanceText = (app: string, via: string, host: string, verb = "may contact") =>
    via === app ? `${app} ${verb} ${host}` : `${app}, through ${via}, ${verb} ${host}`;

/** What the user is told before allowing: the host's own words, the same in every client. */
export const ALLOWING_MEANS =
    "It can send that host anything it knows about you here. The outside host learns which network you came from (the Origin header).";

// ---------------------------------------------------------------- the two frames' words to each other
//
// `/outside.html` and the `/host.html` frame above it are two windows of ONE origin, and after the child's first
// message they speak over A PORT, not from window to window. The reason is an engine's. A window is told by the
// browser which window a message came from (`event.source`), and Playwright's WebKit 27.2 was seen to tell it
// wrongly between two windows of one origin: a message posted from a promise's reaction or from a timer, by a
// call that stands in tail position of strict code all the way down (`(m) => window.parent.postMessage(m, ...)`,
// which is how an answer is posted once a request has come back), arrives with THE RECEIVING WINDOW ITSELF as its
// source. The child's answer came to its parent as if the parent had sent it, and was not taken. A message posted
// while a script first runs has the right source there, and a message on a port has none to get wrong. So:
//   - the child makes a channel and hands one port to its parent's window in the ONE message it ever posts to
//     that window, as its script first runs, for its own origin only (`serveOutside`);
//   - the parent takes that port from its own child of its own origin and from nobody else, and every request and
//     every answer after that is on the port (outside-client.ts).
// Whoever holds the port is therefore a parent of the child's own origin, or somebody that parent gave it to.

/** The child's one message to its parent's WINDOW: it is there, and the port that comes with it is where it is asked. */
export type OutsideReady = { psibaseOutside: 1; ready: true };
/** What the parent posts on the port (`n`: its own number for the request). */
export type OutsideAsk = { n: number; chain: string; user: string; app: string; via: string; request: OutsideRequest };
/** What the child posts back on it. */
export type OutsideSaid = { n: number; ok: true; answer: OutsideResponse } | { n: number; ok: false; error: string };

/** The window of `/outside.html`, as far as its script uses it. */
export type OutsideChild = {
    parent: { postMessage(message: OutsideReady, targetOrigin: string, transfer: Transferable[]): void };
    location: { origin: string };
};

/**
 * ALL THAT `/outside.html` RUNS (../outside-frame.ts calls it as the page's script first runs, and does nothing
 * else): it hands its parent the port, and for each request that comes on the port it reads the user's list
 * ITSELF (`has`), makes the request if the host is on it, and posts what became of it. Not framed, it does nothing.
 */
export const serveOutside = (win: OutsideChild, has: (chain: string, user: string, app: string, via: string, host: string) => Promise<boolean>, env?: OutsideEnv): void => {
    if ((win.parent as unknown) === win) return;
    const { port1: mine, port2: parents } = new MessageChannel();
    const text = (v: unknown) => (typeof v === "string" ? v : "");
    mine.onmessage = (event: MessageEvent) => {
        const ask = event.data as Partial<OutsideAsk> | null;
        if (!ask || !Number.isSafeInteger(ask.n) || !ask.request) return;
        const answer = (said: { ok: true; answer: OutsideResponse } | { ok: false; error: string }) => mine.postMessage({ n: ask.n as number, ...said } satisfies OutsideSaid);
        const r = ask.request as Partial<OutsideRequest>;
        const request: OutsideRequest = {
            host: text(r.host),
            method: text(r.method),
            path: text(r.path),
            contentType: text(r.contentType),
            body: r.body instanceof Uint8Array ? r.body : new Uint8Array(),
        };
        const [chain, user, app, via] = [text(ask.chain), text(ask.user), text(ask.app), text(ask.via)];
        outsideIfAllowed({ chain, user, app, via }, request, has, env).then(
            (response) => answer({ ok: true, answer: response }),
            (e) => answer({ ok: false, error: String((e as Error)?.message ?? e) }),
        );
    };
    // THE ONE MESSAGE TO THE PARENT'S WINDOW, posted while the page's script first runs (see above), for a parent
    // of this page's own origin only: any other parent is handed nothing, and so can ask nothing.
    win.parent.postMessage({ psibaseOutside: 1, ready: true }, win.location.origin, [parents]);
};
