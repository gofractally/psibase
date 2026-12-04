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
//      origin (`/common/accept-session`, which takes it from no other).
//   2. WHO THE APP IS ENTERED AS, for the supervisor's plugins: told as a
//      sign-in page tells them (`adopt-vault-account-for`), so that the
//      app's pages find the account signed in when they load.
//
//   page  -> arrive/finish
//   frame -> arrive/done { }      the host has its session
//   frame -> arrive/nothing       nothing waited, or it was not accepted: sign in the usual way
//
// Every message carries `v: 1` and the page's `id`.
//
// WHO IS ANSWERED: the direct parent only, only when it is the top-level
// page, and only an app host of this network. THE PAGE IS GIVEN NOTHING: not
// the sign-in, not the session, not the account's name. An app's own page
// that framed this and asked would at most have a visitor who has just made
// an account for that very app entered a moment sooner.
import { siblingUrl } from "@psibase/common-lib";

import { ofThisNetwork, serviceFromOrigin } from "./host/origin";
import { noteArrival, recordArrival } from "./arrived-list";
import { markSigned } from "./signed-mark";
import { vaultRequest } from "./vault-client";

const APP = /^[a-z][a-z0-9-]{0,17}$/;
const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;

const fromB64Url = (value: string): Uint8Array => {
    const b64 = value.replace(/-/g, "+").replace(/_/g, "/");
    return Uint8Array.from(atob(b64 + "=".repeat((4 - (b64.length % 4)) % 4)), (c) => c.charCodeAt(0));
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

    // The app host's session, and with it the identity the network's other hosts count this
    // browser's requests under: set by the node, by the step every sign-in ends with
    // (`/common/accept-session`), which takes it from this origin and no other. A sign-in page
    // makes that step by sending the visitor; here it is a request, since the visitor is on the
    // app's host already. Its answer is a page for a visitor and is not read: if the host was not
    // given its session, the node sends the visitor to sign in when the entering page goes on.
    await fetch(`${appOrigin}/common/accept-session`, {
        method: "POST",
        mode: "no-cors",
        credentials: "include",
        headers: { "Content-Type": "application/x-www-form-urlencoded" },
        body: new URLSearchParams({ token: session.access_token, maxAge: String(30 * 24 * 3600), path: "/" }),
    });

    // Who the app is entered as, for the plugins; and the account, for the sign-in pages (arrived-list.ts), with the
    // sign-in the vault's page made to the supervisor itself.
    const own = typeof (arrived as { own?: unknown }).own === "string" ? (arrived as { own: string }).own : undefined;
    const credentialId = typeof (arrived as { credentialId?: unknown }).credentialId === "string" ? (arrived as { credentialId: string }).credentialId : "";
    try {
        const held = await vaultRequest("host", "host", { op: "ks/held", app });
        const apart = held.ok && (held.value as { partition?: boolean }).partition === true;
        if (apart) {
            // This frame's storage is the app's partition: the sign-in goes on UNEXCHANGED, for a sign-in page to
            // exchange where it will keep the session. No token is put where it travels.
            noteArrival({ app, account, credentialId, ...(own ? { login: own, until: Date.now() + 240_000 } : {}) });
        } else {
            // This frame's storage IS the sign-in pages': the session is made and kept here, as they keep theirs.
            let made: { token: string; exp: number } | undefined;
            if (own) {
                const mine = await fetch(siblingUrl(null, "transact", "/login"), {
                    method: "POST",
                    headers: { "Content-Type": "application/octet-stream", Accept: "application/json" },
                    body: new Blob([fromB64Url(own).buffer as ArrayBuffer]),
                }).catch(() => undefined);
                const said = mine?.ok ? ((await mine.json()) as { access_token?: unknown }) : {};
                if (typeof said.access_token === "string" && said.access_token) made = { token: said.access_token, exp: Math.floor(Date.now() / 1000) + 30 * 24 * 3600 - 60 };
            }
            recordArrival({ app, account, credentialId }, made);
        }
        markSigned(true);
        const { startLegacySupervisor } = await import("./legacy-start");
        await (await startLegacySupervisor()).arrivedAs(appOrigin, account);
    } catch (e) {
        // The host has its session all the same; the app's own frame asks the vault's who it is entered as.
        console.warn(`arrive: the account was not recorded for the plugins (${(e as Error)?.message ?? e})`);
    }
    return "done";
};

const answered = new Set<string>();

window.addEventListener("message", (event: MessageEvent) => {
    if (window.parent === window || event.source !== window.parent || window.parent !== window.top) return;
    if (!ofThisNetwork(event.origin)) return;
    const app = serviceFromOrigin(event.origin);
    if (!app || !APP.test(app) || app === "supervisor" || app === "vault") return;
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
