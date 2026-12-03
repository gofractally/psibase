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
import { epochs } from "./epoch";
import { type Pending, dropPending, newRequest, pendingRequest } from "./request";
import { AHEAD_S, GOOD_FOR_S, decodeStatement, digestOf, isStatement, transitOf } from "./statement";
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

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
/** This network's chain id, hex; nothing if it could not be asked. */
const chainHex = async (): Promise<string | undefined> => {
    const chain = await fetch("/common/chainid").then((r) => (r.ok ? r.json() : undefined));
    return typeof chain === "string" ? chain.toLowerCase() : undefined;
};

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
        return { type: "enter/begun", request: await newRequest(shared, shared ? [] : await heldHere(app).catch(() => [])) };
    } catch {
        return { type: "enter/failed", reason: "storage" };
    }
};

/**
 * A STATEMENT, in place of a sealed grant: the app is entered as an account
 * whose grant is here (statement.ts). Believed only if every one of these
 * holds, and then that grant is noted as the one placed last:
 * - it answers THIS frame's pending request (its nonce), which the caller
 *   drops whatever comes of this: one use;
 * - it is for the app whose page holds this frame, on this network, and was
 *   signed within the last few minutes;
 * - it is the LAST answer that was made for this browser: its hash is what
 *   the node gives up for the vault's host, once (a statement from an
 *   earlier round with the same request, held back by the page, is not);
 * - a grant for the account it names is kept here for this app and still
 *   stands, and the signature is by that grant's own signing key (kept.ts).
 * The page that hands it over is not believed in anything: it cannot make
 * one (it has no key), change one (the account is inside what is signed),
 * or use one twice.
 */
const believed = async (app: string, pending: Pending, value: string): Promise<boolean> => {
    const statement = decodeStatement(value);
    if (!statement) return false;
    const { stated, signed, signature } = statement;
    if (stated.nonce.length !== pending.nonce.length || !stated.nonce.every((b, i) => b === pending.nonce[i])) return false;
    if (stated.app !== app) return false;
    const now = Math.floor(Date.now() / 1000);
    if (stated.time > now + AHEAD_S || stated.time < now - GOOD_FOR_S) return false;
    if ((await take("key")) !== (await transitOf(value))) return false;
    const chain = await chainHex();
    if (!chain || chain !== hex(stated.chainId)) return false;
    return (await import("./kept")).enteredAs(chain, stated.account, app, epochs(), await digestOf(signed), signature);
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
            if (!(await believed(app, pending, sealed).catch(() => false))) return again();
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
    void (message.type === "enter/begin" ? begin(app) : finish(app, message.grant ?? null)).then((answer) =>
        window.parent.postMessage({ v: 1, id: message.id, ...answer }, origin),
    );
});
