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
//   page  -> enter/finish { grant }       the fragment's sealed grant, or a statement
//                                         that the app is entered as an account whose
//                                         grant is here already (statement.ts), or null
//   frame -> enter/kept                   opened and kept, or believed: go on
//   frame -> enter/direct                 nothing was needed: the vault's own storage is seen here
//   frame -> enter/again { request }      no key here and nothing that opens: once more, with this request
//   frame -> enter/failed { reason }
//
//   page  -> enter/collect                the visitor comes from the vault's own page, which
//                                         made an account's keys for this app and left them,
//                                         sealed, with the node (gofractally/psibase#2390)
//   frame -> enter/collected              taken, opened and kept
//   frame -> enter/direct                 nothing was needed: the vault's own storage is seen here
//   frame -> enter/nothing                nothing waited, or it did not open
//
// `enter/begin` also leaves the request with the node for this app
// (transit.ts `otk`), where the vault's own page finds it however many
// pages of other hosts the visitor passes on the way: nothing has to carry
// it. It goes in the address too, as before, for a browser that does not
// keep the cookie.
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
import { forPost } from "../keystore-wire";
import { inviteRelay } from "../passkey/invite-round";
import * as store from "../store";
import { isAppName, keysFor, leaveOtk, take } from "../transit";
import { decodeGrant } from "./grant";
import { epochs } from "./epoch";
import { dropPending, newRequest, pendingRequest } from "./request";
import { believed, chainHex } from "./believed";
import { isStatement } from "./statement";
import { openWith } from "./transport";

const root = location.host.slice(location.host.indexOf(".") + 1);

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
    // (Not the supervisor's host either: its name is no app's, transit.ts.)
    return isAppName(app) ? app : undefined;
};

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/**
 * The accounts whose grants for `app` are kept here and still stand, the one
 * placed last first: the request says so by a tag for each (transport.ts),
 * and an entry as one of them then fetches nothing. (What reads the grants
 * names a signing key by its public key, which takes the curves' code: it is
 * asked for only where there is a grant at all. A visitor who has none here
 * loads none of it.)
 */
const heldHere = async (app: string): Promise<string[]> => {
    if (!(await store.idsWith("grant:")).length) return [];
    return (await (await import("./kept")).heldFor(app, epochs())).map((h) => h.account);
};

const begin = async (app: string): Promise<object> => {
    if (!globalThis.crypto?.subtle || !globalThis.indexedDB) return { type: "enter/failed", reason: "unsupported" };
    try {
        // (A hint, said as it is seen: the vault's own page decides nothing on it that it could not undo.)
        const shared = await store.seesOwnPage();
        const request = await newRequest(shared, shared ? [] : await heldHere(app).catch(() => []));
        // (Waited for, a moment at most: the page above leaves as soon as it is answered. transit.ts `leaveOtk`.)
        await leaveOtk(app, request);
        return { type: "enter/begun", request };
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
        // (The request of a second round says nothing of what is held
        // here: that round goes by the vault's own page, which places the
        // keys anew, whatever went wrong in this one.)
        const again = async () => ({ type: "enter/again", request: await newRequest(false) });
        const pending = await pendingRequest();
        if (typeof sealed !== "string" || !sealed || !pending) return again();
        if (isStatement(sealed)) {
            // Believed or not, the request it answers is used up: `again`
            // puts a new one in its place.
            if (!(await believed(app, pending, sealed, epochs()).catch(() => false))) return again();
            await dropPending();
            return { type: "enter/kept" };
        }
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
            if ((await chainHex()) !== hex(grant.chainId)) return again();
            // (Asked for only now: what keeps a grant names its signing key by
            // its public key, which takes the curves' code. A visitor on the
            // way OUT loads none of it.)
            await (await import("./kept")).keepGrant(grant);
            grant.signingKey.secret.fill(0);
            grant.serviceSecret.fill(0);
            grant.portable?.fill(0);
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

/**
 * What the vault's own page left for this app's pages (transit.ts `keys`):
 * the sealed grant and the sealed one-time key, joined by a dot. Opened with
 * the one-time key this partition kept when it made its request, and kept as
 * any grant is. Where this frame sees the vault's own storage there is
 * nothing to keep: what waited is taken all the same, so that it is not left.
 */
const collect = async (app: string): Promise<object> => {
    try {
        // (Only where this frame made a request: transit.ts `keysFor`.)
        const pending = await pendingRequest();
        const waiting = await keysFor(app, !!pending);
        if (await store.seesOwnPage()) {
            await dropPending();
            return { type: "enter/direct" };
        }
        if (!waiting) return { type: "enter/nothing" };
        const dot = waiting.indexOf(".");
        if (!pending || dot < 1) return { type: "enter/nothing" };
        const request = { publicHalf: pending.publicHalf, nonce: pending.nonce, shared: false };
        const grant = decodeGrant(await openWith(pending.privateKey, request, "grant", app, { message: waiting.slice(0, dot), key: waiting.slice(dot + 1) }));
        if (grant.app !== app || (await chainHex()) !== hex(grant.chainId)) return { type: "enter/nothing" };
        await (await import("./kept")).keepGrant(grant);
        grant.signingKey.secret.fill(0);
        grant.serviceSecret.fill(0);
        grant.portable?.fill(0);
        await dropPending();
        return { type: "enter/collected" };
    } catch {
        return { type: "enter/nothing" };
    }
};

/** One answer for each question: a second message with an id that was answered is ignored. */
const answered = new Set<string>();
const relay = inviteRelay();

window.addEventListener("message", (event: MessageEvent) => {
    if (window.parent === window || event.source !== window.parent || window.parent !== window.top) return;
    const app = appOf(event.origin);
    if (!app) return;
    const above = location.ancestorOrigins;
    if (above && (above.length !== 1 || above[0] !== event.origin)) return;
    const message = event.data as { v?: unknown; id?: unknown; type?: unknown; grant?: unknown } | null;
    if (!message || message.v !== 1 || typeof message.id !== "string" || message.id.length > 64) return;
    if (app === "home" && message.type === "enter/invite") {
        if (answered.has(message.id)) return;
        answered.add(message.id);
        const origin = event.origin;
        void relay(event.data, () => begin(app))
            .catch(() => ({ type: "enter/failed" }))
            .then((answer) => window.parent.postMessage(forPost({ v: 1, id: message.id, ...answer }), origin));
        return;
    }
    if (message.type !== "enter/begin" && message.type !== "enter/finish" && message.type !== "enter/collect") return;
    const id = `${message.type}\n${message.id}`;
    if (answered.has(id)) return;
    answered.add(id);
    const origin = event.origin;
    // WHAT IS POSTED IS THE WALKED MESSAGE (../keystore-wire.ts `forPost`), as everything this origin posts to another
    // window is: an array in an answer that is a window onto a larger buffer would take that whole buffer to the app's
    // page. What the walk cannot look into is not posted, and the page above goes on as it does with no answer.
    void (message.type === "enter/begin" ? begin(app) : message.type === "enter/collect" ? collect(app) : finish(app, message.grant ?? null)).then((answer) =>
        window.parent.postMessage(forPost({ v: 1, id: message.id, ...answer }), origin),
    );
});
