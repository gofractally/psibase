// AN ACCOUNT'S SIGNED SIGN-IN, MADE THE APP HOST'S SESSION: the two requests of this origin that turn a sign-in the
// vault's own page signed (Vault ui/src/login-tx.ts) into the session of the app's host. Shared by the frame a new
// account arrives through (arrive.ts) and the sign-in page on its way back from the vault's page
// (sign-in/vault-login.ts).
//
//   1. `/login` on the transact host: the packed signed sign-in, exchanged for a session token. The sign-in is good
//      once: whatever comes of it, it is not kept.
//   2. `<app>/common/set-host-cookie`: the node sets the token as the app host's session, on this origin's request
//      and no other's.
const fromB64Url = (value: string): Uint8Array => {
    const b64 = value.replace(/-/g, "+").replace(/_/g, "/");
    return Uint8Array.from(atob(b64 + "=".repeat((4 - (b64.length % 4)) % 4)), (c) => c.charCodeAt(0));
};

/** True where the app's host has its session now. `loginAddress`: `/login` of the transact host. */
export const exchangeLogin = async (loginAddress: string, appOrigin: string, login: string, send: typeof fetch = fetch): Promise<boolean> => {
    const reply = await send(loginAddress, {
        method: "POST",
        headers: { "Content-Type": "application/octet-stream", Accept: "application/json" },
        body: new Blob([fromB64Url(login).buffer as ArrayBuffer]),
    });
    if (!reply.ok) return false;
    const session = (await reply.json()) as { access_token?: unknown };
    if (typeof session.access_token !== "string" || !session.access_token) return false;

    // THE APP HOST'S SESSION, set by the node on this origin's request and no other's.
    const set = await send(`${appOrigin}/common/set-host-cookie`, {
        method: "POST",
        credentials: "include",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name: "SESSION", value: session.access_token, maxAge: 30 * 24 * 3600, httpOnly: true }),
    });
    return set.ok;
};
