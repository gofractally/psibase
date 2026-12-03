// The vault's frame in the ENTERING PAGE: the page the node serves on an
// app's own host to a visitor who is not signed in there (gofractally/
// psibase#2380), before and after sign-in. Its one job is to have a key for
// that app's pages when the visitor arrives: it says whether one is needed
// here, and takes the grant the vault's own page made (gofractally/
// psibase#2334, "the form chosen" and the messages of section 2d, which
// this follows exactly).
//
//   page  -> enter/begin                  make ready
//   frame -> enter/begun { request }      carry this to the sign-in page, unread
//   frame -> enter/failed { reason }      `unsupported` | `storage`
//
//   page  -> enter/finish { grant }       the fragment's sealed grant, or null
//   frame -> enter/kept                   opened and kept: go on
//   frame -> enter/direct                 nothing was needed: the vault's own storage is seen here
//   frame -> enter/again { request }      no key here and nothing that opens: once more, with this request
//   frame -> enter/failed { reason }
//
// Every message carries `v: 1` and the page's `id`; an answer repeats the
// id. A message of another version is ignored.
//
// WHO IS ANSWERED: the direct parent only, only when that parent is the
// top-level page, and only when its origin is an app host of this network
// (one label under the network's host, and not the vault's own). The
// origin is the message's own, which its sender cannot choose, and the
// browser's list of ancestors where it gives one. This document approves
// nothing and shows nothing; what it keeps, it keeps in this origin's
// storage, which no app's script reads.
import * as store from "../store";
import { take } from "../transit";
import { decodeGrant } from "./grant";
import { dropPending, newRequest, pendingRequest } from "./request";
import { openWith } from "./transport";

const root = location.host.slice(location.host.indexOf(".") + 1);
const APP = /^[a-z][a-z0-9-]{0,17}$/;

/** The app whose host `origin` is, if it is an app host of this network. */
const appOf = (origin: string): string | undefined => {
    let url: URL;
    try {
        url = new URL(origin);
    } catch {
        return undefined;
    }
    if (url.protocol !== location.protocol || url.origin !== origin) return undefined;
    if (!url.host.endsWith(`.${root}`)) return undefined;
    const app = url.host.slice(0, url.host.length - root.length - 1);
    return APP.test(app) && app !== "vault" ? app : undefined;
};

const begin = async (): Promise<object> => {
    if (!globalThis.crypto?.subtle || !globalThis.indexedDB) return { type: "enter/failed", reason: "unsupported" };
    try {
        // (A hint, said as it is seen: the vault's own page decides nothing on it that it could not undo.)
        return { type: "enter/begun", request: await newRequest(await store.seesOwnPage()) };
    } catch {
        return { type: "enter/failed", reason: "storage" };
    }
};

const finish = async (app: string, sealed: unknown): Promise<object> => {
    try {
        // Looked at again, now: if the vault's own storage is seen here,
        // nothing was needed, and what was sent is discarded.
        if (await store.seesOwnPage()) {
            await dropPending();
            return { type: "enter/direct" };
        }
        const again = async () => ({ type: "enter/again", request: await newRequest(false) });
        const pending = await pendingRequest();
        if (typeof sealed !== "string" || !sealed || !pending) return again();
        // The sealed one-time key, taken from the node once. None (it was
        // taken, it ran out, the browser did not send it): once more.
        const key = await take("key");
        if (!key) return again();
        try {
            const request = { publicHalf: pending.publicHalf, nonce: pending.nonce, shared: false };
            const grant = decodeGrant(await openWith(pending.privateKey, request, "grant", app, { message: sealed, key }));
            // It is for this app's pages and no other's (the seal says so
            // too), and for the network this frame is of.
            if (grant.app !== app) return again();
            const chain = await fetch("/common/chainid").then((r) => (r.ok ? r.json() : undefined));
            if (typeof chain !== "string" || chain.toLowerCase() !== Array.from(grant.chainId, (b) => b.toString(16).padStart(2, "0")).join("")) return again();
            // (Asked for only now: what keeps a grant names its signing key by
            // its public key, which takes the curves' code. A visitor on the
            // way OUT loads none of it.)
            await (await import("./kept")).keepGrant(grant);
            grant.signingKey.secret.fill(0);
            grant.serviceSecret.fill(0);
        } catch {
            // Not sealed to this frame's key, or not a grant: nothing that opens.
            return again();
        }
        await dropPending();
        return { type: "enter/kept" };
    } catch {
        return { type: "enter/failed", reason: "storage" };
    }
};

/** One answer for each question: a second message with an id that was answered is ignored. */
const answered = new Set<string>();

window.addEventListener("message", (event: MessageEvent) => {
    if (window.parent === window || event.source !== window.parent || window.parent !== window.top) return;
    const app = appOf(event.origin);
    if (!app) return;
    const above = location.ancestorOrigins;
    if (above && (above.length !== 1 || above[0] !== event.origin)) return;
    const message = event.data as { v?: unknown; id?: unknown; type?: unknown; grant?: unknown } | null;
    if (!message || message.v !== 1 || typeof message.id !== "string" || message.id.length > 64) return;
    if (message.type !== "enter/begin" && message.type !== "enter/finish") return;
    const id = `${message.type}\n${message.id}`;
    if (answered.has(id)) return;
    answered.add(id);
    const origin = event.origin;
    void (message.type === "enter/begin" ? begin() : finish(app, message.grant ?? null)).then((answer) =>
        window.parent.postMessage({ v: 1, id: message.id, ...answer }, origin),
    );
});
