// A NEW ACCOUNT ARRIVES AT AN APP (gofractally/psibase#2390, "Signing up
// belongs to the node's sign-up service").
//
// The visitor made the account on the vault's own page, which sent them
// straight to the app: no page of the supervisor was on the way. So the two
// things a sign-in page did at its last step are done HERE, in a frame of
// the supervisor's origin that the app's entering page holds for the
// moment:
//
//   1. THE APP HOST'S SESSION. The vault's page signed the account's sign-in
//      for the app, with the account's own key, and left it with the node
//      for this app. The vault's frame under this one takes it (`ks/arrived`)
//      and hands it here; it is exchanged for the session (`/login`), and
//      the node sets it as the app host's cookie by a request from this
//      origin (`/common/set-host-cookie`, which takes it from no other).
//      The network-wide visitor identity is the passkey's GUEST, whose
//      login the vault's page signed for the supervisor: never an account.
//   2. WHO THE APP IS ENTERED AS, for the supervisor's plugins: told as a
//      sign-in page tells them (`adopt-vault-account-for`), so that the
//      app's pages find the account signed in when they load.
//
//   page  -> arrive/finish
//   frame -> arrive/done { }      the host has its session
//   frame -> arrive/nothing       nothing waited, or it was not accepted: sign in the usual way;
//                                 or the host has its session and this app's pages have no keys
//                                 of the account (`keyless`): the same round places them;
//                                 or the host has its session, the plugins are told, and this
//                                 frame's storage is kept apart from the sign-in pages': the same
//                                 round has a sign-in page take the arrival up (see below)
//
// WHERE THIS FRAME'S STORAGE IS KEPT APART, THE PERSON GOES ROUND BY A SIGN-IN PAGE ONCE, AT ONCE
// (gofractally/psibase#3413). The sign-in pages make their own session from the guest's login, which is good for
// two minutes (arrived-list.ts). Where this frame's storage is theirs, that is done here. Where it is kept apart
// (Safari, and an app installed from it), only a sign-in page that is a page of its own can do it, and nothing
// brought a new person to one: whoever opened the app again later than two minutes after signing up was asked to
// sign in again, by the dock's note. So the page is answered `nothing`, AFTER all of the arrival is done, and sends
// the person round as for any sign-in. The sign-in page takes the arrival up, makes no second sign-in, and leaves
// the vault its note for that visit (sign-in/quiet-entry.ts rule 6), on which the vault's own page gives this app's
// pages again, unasked, the keys it made for them at the sign-up. ONLY WHERE THE NODE TOOK THE GUEST'S LOGIN FROM
// THIS FRAME A MOMENT AGO: with none to exchange, a sign-in page would have no session to make and would show its
// first screen at the end of a sign-up; there the answer is `done`, as it was.
//
// Every message carries `v: 1` and the page's `id`.
//
// WHO IS ANSWERED: the direct parent only, only when it is the top-level
// page, and only an app host of this network. THE PAGE IS GIVEN NOTHING: not
// the sign-in, not the session, not the account's name. An app's own page
// that framed this and asked would at most have a visitor who has just made
// an account for that very app entered a moment sooner.
import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { siblingUrl } from "@psibase/common-lib";

import { askerEnteredByPerson } from "./host/entered-as";
import { DOCK_APP, ofThisNetwork, serviceFromOrigin } from "./host/origin";
import { type GuestProof, keepArrival, redeem } from "./arrived-list";
import { forgetAskerLeft } from "./left-list";
import { nodeOwn } from "./sign-in/node-own";
import { markSigned, vaultSaid } from "./signed-mark";
import { lifeOf } from "./token-life";
import { vaultRequest } from "./vault-client";

const APP = appNamePattern;
const ACCOUNT = accountNamePattern;

const fromB64Url = (value: string): Uint8Array => {
    const b64 = value.replace(/-/g, "+").replace(/_/g, "/");
    return Uint8Array.from(atob(b64 + "=".repeat((4 - (b64.length % 4)) % 4)), (c) => c.charCodeAt(0));
};
/**
 * THE ACCOUNT'S KEYS ARE NOT UNDER THIS APP'S PAGES: the vault's frame here keeps its storage apart (`ks/held` says
 * `partition`) and holds no grant of `account`, because nothing of this app's pages had asked for one before the
 * account was made (the visitor began at a page of another host: a person's invite link). The host has its session,
 * and nothing could be signed as the account here.
 */
export const keyless = (held: unknown, account: string): boolean => {
    const said = held as { partition?: unknown; accounts?: unknown } | undefined;
    if (said?.partition !== true) return false;
    return !(Array.isArray(said.accounts) && said.accounts.includes(account));
};

const finish = async (appOrigin: string, app: string): Promise<"done" | "nothing"> => {
    const answer = await vaultRequest("host", "host", { op: "ks/arrived", app });
    const arrived = answer.ok ? (answer.value as { account?: unknown; login?: unknown }) : undefined;
    const account = arrived?.account;
    if (typeof account !== "string" || !ACCOUNT.test(account) || typeof arrived?.login !== "string") return "nothing";

    // The sign-in, for the session. It is good once: whatever comes of it, it is not kept.
    const reply = await fetch(siblingUrl(null, "transact", "/login"), {
        method: "POST",
        headers: { "Content-Type": "application/octet-stream", Accept: "application/json" },
        body: new Blob([fromB64Url(arrived.login).buffer as ArrayBuffer]),
    });
    if (!reply.ok) return "nothing";
    const session = (await reply.json()) as { access_token?: unknown };
    if (typeof session.access_token !== "string" || !session.access_token) return "nothing";
    // A SESSION WITH NO LIFE LEFT IS NO SESSION: a token that has run out, like one that does not say when it does,
    // is not set as the host's cookie (the node is not asked), and the page is told nothing waited.
    const maxAge = lifeOf(session.access_token);
    if (maxAge === undefined || maxAge <= 0) return "nothing";

    // THE APP HOST'S SESSION, set by the node on this origin's request and no other's.
    const set = await fetch(`${appOrigin}/common/set-host-cookie`, {
        method: "POST",
        credentials: "include",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name: "SESSION", value: session.access_token, maxAge, httpOnly: true }),
    });
    if (!set.ok) return "nothing";
    // THE DOCK HAS ITS SESSION, at the end of a sign-up: the person is in it by their own doing, and the standing note
    // that the dock was left is dropped HERE, at once (host/entered-as.ts `askerEnteredByPerson`; gofractally/
    // psibase#3452). The dock's page names the account from the node's word before the frame under it has entered, and
    // a tab that left then never reached that frame's drop. NOT ABOVE: until the node has set the session nobody is in
    // the dock, and a page that asks with nothing waiting was answered long before this. Another app: nothing.
    forgetAskerLeft(askerEnteredByPerson(app, account, true, false));

    // THE GUEST: the passkey's guest login, which the vault's page signed for the supervisor, exchanged here for a
    // session that names no account. The network-wide visitor identity is set from IT and never from an account's
    // session (`visitorOnly`: the step every sign-in ends with, made as a request, sets that one cookie and leaves
    // the host's session alone); the supervisor's own requests go under it.
    const said = arrived as { guest?: GuestProof; credentialId?: unknown; byKey?: unknown };
    const proof = said.guest && typeof said.guest.key === "string" && typeof said.guest.sig === "string" && typeof said.guest.exp === "number" ? said.guest : undefined;
    const credentialId = typeof said.credentialId === "string" ? said.credentialId : "";
    // WHICH KIND OF ID THAT IS, as the vault's frame says it with the id (`byKey`: the account was made with its secret
    // key typed, and the id stands in for a passkey's): it goes into the account's record with the id (opened-by.ts).
    const byKey = credentialId !== "" && said.byKey === true;
    const guest = proof ? await redeem(siblingUrl(null, "transact", "/guest-login"), proof) : undefined;
    if (guest) {
        await fetch(`${appOrigin}/common/accept-session`, {
            method: "POST",
            mode: "no-cors",
            // (Said with the request too: see arrive.html. The node takes this from this origin alone.)
            referrerPolicy: "strict-origin-when-cross-origin",
            credentials: "include",
            headers: { "Content-Type": "application/x-www-form-urlencoded" },
            body: new URLSearchParams({ token: guest.token, maxAge: String(Math.max(0, guest.exp - Math.floor(Date.now() / 1000))), path: "/", visitorOnly: "1" }),
        }).catch(() => undefined);
    }

    // (Whether the page sends the person round by a sign-in page although all was done here: the header, #3413.)
    let round = false;
    // Who the app is entered as, for the plugins; and the account, for the sign-in pages (arrived-list.ts).
    try {
        const held = await vaultRequest("host", "host", { op: "ks/held", app });
        // (Where the vault's frame says it is not kept apart, neither is this one: its storage is the sign-in pages', and the mark says so. signed-mark.ts `vaultSaid`.)
        if (held.ok) vaultSaid(held.value);
        const apart = held.ok && (held.value as { partition?: boolean }).partition === true;
        // This frame's storage IS the sign-in pages': recorded at once, with the guest's session. KEPT APART (the
        // app's partition): for the sign-in pages the guest login goes on UNEXCHANGED in the note (no token is put
        // where it travels), and under the dock's page the account is recorded here too (arrived-list.ts
        // `keepArrival`); this frame keeps the guest's session for its own requests, as a frame of this origin does.
        keepArrival({ app, account, credentialId, byKey, ...(apart && proof ? { proof } : {}) }, apart, app === DOCK_APP, guest);
        if (apart && guest) window.localStorage.setItem("psibase.guest-session.v1", JSON.stringify({ ...guest, credentialId }));
        markSigned(true);
        // (`keyless`.) The page is told `nothing`, and sends the visitor round by the sign-in page with a request of the
        // vault's frame, as for any sign-in: that page takes the arrival up, makes no second sign-in, and has the
        // vault's own page give this app's pages their keys (arrived-list.ts `arrivedAt`). No passkey is asked for.
        if (held.ok && keyless(held.value, account)) return "nothing";
        // KEPT APART, AND THE NODE TOOK THE GUEST'S LOGIN HERE A MOMENT AGO (so the note holds one a sign-in page can
        // still exchange): the page is answered `nothing` below, once the plugins are told, whatever comes of the telling.
        round = apart && guest !== undefined;
        const { startLegacySupervisor } = await import("./legacy-start");
        // (With what the vault's frame answered: the telling is noted as this storage's taking up, supervisor.ts `arrivedAs`.)
        await (await startLegacySupervisor()).arrivedAs(appOrigin, account, held.ok ? held.value : undefined);
    } catch (e) {
        // The host has its session all the same; the app's own frame asks the vault's who it is entered as.
        console.warn(`arrive: the account was not recorded for the plugins (${(e as Error)?.message ?? e})`);
    }
    return round ? "nothing" : "done";
};

/**
 * WHETHER AN ACCOUNT ARRIVES AT `app`, the app of the page that holds this frame: an app's name, and not this host's,
 * the vault's, or ONE OF THE NODE'S OWN SERVICES (sign-in/node-own.ts; gofractally/psibase#3386). At such a host no
 * session is set, the plugins are not told that it is entered as anybody, and no arrival is noted.
 */
export const arrivesAt = (app: string | null | undefined): app is string => !!app && APP.test(app) && app !== "supervisor" && app !== "vault" && !nodeOwn(app);

const answered = new Set<string>();

window.addEventListener("message", (event: MessageEvent) => {
    if (window.parent === window || event.source !== window.parent || window.parent !== window.top) return;
    if (!ofThisNetwork(event.origin)) return;
    const app = serviceFromOrigin(event.origin);
    if (!arrivesAt(app)) return;
    const above = window.location.ancestorOrigins;
    if (above && (above.length !== 1 || above[0] !== event.origin)) return;
    const message = event.data as { v?: unknown; id?: unknown; type?: unknown } | null;
    if (!message || message.v !== 1 || typeof message.id !== "string" || message.id.length > 64 || message.type !== "arrive/finish") return;
    if (answered.has(message.id)) return;
    answered.add(message.id);
    const origin = event.origin;
    void finish(origin, app)
        .catch((e) => {
            console.debug(`arrive: ${(e as Error)?.message ?? e}`);
            return "nothing" as const;
        })
        .then((outcome) => window.parent.postMessage({ v: 1, id: message.id, type: `arrive/${outcome}` }, origin));
});
