// THE FRAME THAT CONTACTS HOSTS OUTSIDE THE NETWORK (gofractally/psibase#2456;
// ../../OUTSIDE-HOSTS.md). `/outside.html` is the one page of the
// supervisor's whose policy has `https:` in `connect-src`, and this file is
// all it runs. It is a child frame of `/host.html` (host/outside-client.ts),
// which hands it one request at a time.
//
// WHY A PAGE OF ITS OWN: `/host.html` also runs the legacy supervisor when a
// transaction is signed, and that gives its privileged plugins a synchronous
// request to any address the page's policy allows (plugin/plugin-host.ts,
// `sendRequest`). Opening `/host.html` to `https:` would have opened that
// too. Nothing but the lines below runs here.
//
// IT TRUSTS NOBODY'S WORD THAT A HOST IS ALLOWED: it reads the user's list
// itself (host/outside-store.ts; the same database, the same storage
// partition as its parent) and refuses what is not on it. So whoever frames
// this page reaches only what the user allowed, for the app and plugin the
// user allowed it for.
//
// It answers only its own parent, only a parent of its own origin.
import { type OutsideRequest, outsideIfAllowed } from "./host/outside";
import { idbOutside } from "./host/outside-store";

/** What the parent posts (`n`: its own number for the request). */
export type OutsideAsk = { psibaseOutside: 1; n: number; chain: string; user: string; app: string; via: string; request: OutsideRequest };

const store = idbOutside(indexedDB);
const text = (v: unknown) => (typeof v === "string" ? v : "");

window.addEventListener("message", (event: MessageEvent) => {
    if (event.source !== window.parent || event.origin !== window.location.origin || window.parent === window) return;
    const ask = event.data as Partial<OutsideAsk> | null;
    if (!ask || ask.psibaseOutside !== 1 || !Number.isSafeInteger(ask.n) || !ask.request) return;
    const answer = (message: object) => window.parent.postMessage({ psibaseOutside: 1, n: ask.n, ...message }, window.location.origin);
    const r = ask.request as Partial<OutsideRequest>;
    const request: OutsideRequest = {
        host: text(r.host),
        method: text(r.method),
        path: text(r.path),
        contentType: text(r.contentType),
        body: r.body instanceof Uint8Array ? r.body : new Uint8Array(),
    };
    const [chain, user, app, via] = [text(ask.chain), text(ask.user), text(ask.app), text(ask.via)];
    outsideIfAllowed({ chain, user, app, via }, request, store.has).then(
        (response) => answer({ ok: true, answer: response }),
        (e) => answer({ ok: false, error: String((e as Error)?.message ?? e) }),
    );
});

// (The parent posts nothing before this: a message to a frame that has no listener yet is lost.)
if (window.parent !== window) window.parent.postMessage({ psibaseOutside: 1, ready: true }, window.location.origin);

// The authenticated lane has a one-shot reply port. It is never reachable
// through a page message or the unauthenticated OutsideRequest format.
import { credentialFetch } from "./host/http-network";
import { desktopLocal } from "./host/desktop-ai";
window.addEventListener("message", (event: MessageEvent) => {
    if (
        event.source !== window.parent ||
        event.origin !== location.origin ||
        window.parent === window ||
        event.data?.psibaseHttp !== 1 ||
        event.ports.length !== 1
    )
        return;
    const reply = event.ports[0];
    const ctrl = new AbortController();
    reply.onmessage = () => ctrl.abort();
    const { policy, input, secret, local } = event.data;
    const result = local === undefined
        ? credentialFetch(policy, input, secret, ctrl.signal)
        : desktopLocal(policy, input, secret, local, ctrl.signal);
    result
        .then(
            (result) => reply.postMessage({ ok: true, result }),
            () => reply.postMessage({ ok: false }),
        )
        .finally(() => reply.close());
});
