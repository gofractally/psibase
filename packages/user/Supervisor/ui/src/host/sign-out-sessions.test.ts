// AFTER "SIGN OUT" IN HOME NO APP'S HOST ANSWERS AS THE PERSON WHO LEFT, and whoever signs in next is shown none of
// their figures (host/sign-out.ts). The frame's sign-out as it is wired in a document of the supervisor's origin
// (`browserDoors`, `endSession`, `endSessionAs`, the sign-in pages' own record), over a browser and a node that are
// modelled here as far as a session goes:
//   - A HOST'S SESSION is a cookie of that host holding a token; the node answers a personal query at the host as
//     the account of a token it still takes, and refuses any other.
//   - THE KEY STORE keeps, for an app, who it is entered as and that account's token for it. ENTERING an app uses a
//     token the key store holds before it asks the vault to sign for a new one (Host auth `set-logged-in-user`),
//     so a token left behind enters the app as its account with no key. LOGGING OUT retires the token at the node,
//     has the host drop its cookie and forgets both (Host accounts `logout`, auth `log-out-user`).
// What is under test is everything between the dock's page asking and those effects.
import { beforeEach, describe, expect, it, vi } from "vitest";

import { accountFor, signedOutHere } from "../sign-in/device";
import { serviceFromOrigin } from "./origin";
import { browserDoors, endSession, endSessionAs, signOutOf } from "./sign-out";

const MINE = "https://supervisor.net.test";
const originOf = (app: string) => `https://${app}.net.test`;
const RECORD = "psibase.accounts.v1";

const world = () => {
    /** The node: the tokens it takes, and each account's figures. */
    const live = new Map<string, string>();
    const figures: Record<string, string> = { alice: "1,000 AURUM", bob: "7 AURUM", carol: "0 AURUM" };
    /** The browser: each app host's session cookie; the vault's keys; the key store. */
    const cookies = new Map<string, string>();
    const keys = new Set<string>();
    const entered = new Map<string, string>();
    const tokens = new Map<string, string>();
    /** The hosts that do not answer (a request to one fails). */
    const down = new Set<string>();
    let made = 0;
    const logout = (app: string) => {
        const user = entered.get(app);
        if (user) {
            const token = tokens.get(`${user} ${app}`);
            if (token) live.delete(token);
            if (down.has(app)) throw new Error(`the host of ${app} did not answer`);
            cookies.delete(app);
            tokens.delete(`${user} ${app}`);
        }
        entered.delete(app);
    };
    return {
        cookies,
        keys,
        entered,
        tokens,
        down,
        /** A sign-in page's round, or this frame's for an app the dock shows: `app` is entered as `account`, and the record says so. */
        enter: (app: string, account: string) => {
            let token = tokens.get(`${account} ${app}`);
            if (!token) {
                if (!keys.has(account)) throw new Error("No key for this account");
                token = `token-${++made}`;
                live.set(token, account);
            }
            const before = entered.get(app);
            if (before && before !== account) {
                const old = tokens.get(`${before} ${app}`);
                if (old) live.delete(old);
                tokens.delete(`${before} ${app}`);
            }
            tokens.set(`${account} ${app}`, token);
            entered.set(app, account);
            cookies.set(app, token);
            const record = JSON.parse(window.localStorage.getItem(RECORD) ?? "{}") as { accounts?: { name: string }[]; apps?: Record<string, string>; current?: string };
            const accounts = [...(record.accounts ?? []).filter((a) => a.name !== account), { name: account, held: true }];
            window.localStorage.setItem(RECORD, JSON.stringify({ ...record, accounts, current: account, apps: { ...record.apps, [app]: account } }));
        },
        /** What `app`'s host answers to a personal query that carries the browser's cookies. */
        personal: (app: string) => {
            const who = live.get(cookies.get(app) ?? "");
            return who ? figures[who] : "sign-in required";
        },
        /** Whether the node still takes a token made for `account`. */
        nodeTakes: (account: string) => [...live.values()].includes(account),
        supervisor: {
            hostSignOut: async (origin: string) => {
                const app = serviceFromOrigin(origin, MINE)!;
                const was = entered.get(app);
                logout(app);
                return was;
            },
            hostSignOutAs: async (origin: string, account: string) => {
                const app = serviceFromOrigin(origin, MINE)!;
                const was = entered.get(app);
                if (was === account) logout(app);
                return was;
            },
        },
        /** The node's `/common/set-host-cookie`, as this origin's `fetch` reaches it. */
        fetch: async (url: string, init?: { method?: string; body?: string }) => {
            const at = new URL(url);
            const app = serviceFromOrigin(at.origin, MINE);
            if (!app || at.pathname !== "/common/set-host-cookie" || init?.method !== "POST") return { ok: false, status: 404 };
            if (down.has(app)) throw new TypeError("Failed to fetch");
            const asked = JSON.parse(init.body ?? "{}") as { name?: string; maxAge?: number };
            if (asked.name === "SESSION" && asked.maxAge === 0) cookies.delete(app);
            return { ok: true, status: 200 };
        },
    };
};

/** The frame's sign-out for the page at `origin`, with the doors a document of the supervisor's origin has. */
const signOut = (w: ReturnType<typeof world>, origin: string) => {
    const noted: string[] = [];
    const done = signOutOf(
        origin,
        browserDoors(
            (of) => endSession(of, w.supervisor),
            (app, account) => endSessionAs(app, account, w.supervisor, undefined, MINE),
            // (The vault forgets the account's key: Vault keystore.ts `ks/left` with the account.)
            async (_app, account) => void (account && w.keys.delete(account)),
            (app, account) => void noted.push(account ? `${app} ${account}` : app),
            () => undefined,
        ),
        MINE,
    );
    return { done, noted };
};

describe("after Sign out in Home", () => {
    let w: ReturnType<typeof world>;
    beforeEach(() => {
        window.localStorage.clear();
        w = world();
        vi.stubGlobal("fetch", w.fetch);
        // ALICE is signed in at Home and has opened three apps; BOB, another account of this browser, is in a fourth.
        w.keys.add("alice").add("bob");
        for (const app of ["home", "ex", "chat", "files"]) w.enter(app, "alice");
        w.enter("tokens", "bob");
    });

    it("NO APP'S HOST ANSWERS AS THE PERSON WHO LEFT: the cookie of each is gone, the node takes none of that account's tokens, and the key store keeps none", async () => {
        // (Until then each answers a personal query as the person who is signed in.)
        for (const app of ["home", "ex", "chat", "files"]) expect(w.personal(app), app).toBe("1,000 AURUM");
        expect(await signOut(w, originOf("home")).done).toBe(true);
        for (const app of ["home", "ex", "chat", "files"]) {
            expect(w.personal(app), app).toBe("sign-in required");
            expect(w.cookies.has(app), app).toBe(false);
            expect(w.tokens.has(`alice ${app}`), app).toBe(false);
            expect(w.entered.has(app), app).toBe(false);
        }
        expect(w.nodeTakes("alice")).toBe(false);
        expect(w.keys.has("alice")).toBe(false);
    });

    it("A SECOND PERSON WHO THEN SIGNS IN IS SHOWN NONE OF THE FIRST PERSON'S FIGURES: not at an app the first one had open, under Home or at its own address, and no sign-in page enters one as the first again", async () => {
        await signOut(w, originOf("home")).done;
        w.keys.add("carol");
        w.enter("home", "carol");
        // (An app Home shows asks its own host with the browser's cookies: nobody's, until it is entered as carol.)
        for (const app of ["ex", "chat", "files"]) expect(w.personal(app), app).toBe("sign-in required");
        // (At its own address the sign-in pages decide who the app is entered as, by their record: nobody is chosen, so they ask.)
        for (const app of ["ex", "chat", "files"]) expect(accountFor(app) || undefined, app).toBeUndefined();
        expect(signedOutHere("alice")).toBe(true);
        // (And the first person's name pressed there gets nowhere without the passkey: no token was left to enter with.)
        for (const app of ["ex", "chat", "files", "home"]) expect(() => w.enter(app, "alice"), app).toThrow(/No key for this account/);
        w.enter("ex", "carol");
        expect(w.personal("ex")).toBe("0 AURUM");
    });

    it("ANOTHER ACCOUNT OF THIS BROWSER IS NOT TOUCHED: its app's host answers as it did, and the record says so", async () => {
        await signOut(w, originOf("home")).done;
        expect(w.personal("tokens")).toBe("7 AURUM");
        expect(w.entered.get("tokens")).toBe("bob");
        expect(w.nodeTakes("bob")).toBe(true);
        expect(w.keys.has("bob")).toBe(true);
        expect(accountFor("tokens")).toBe("bob");
        expect(signedOutHere("bob")).toBe(false);
    });

    it("AN APP'S OWN \"Log out\" LEAVES THAT APP ONLY: the dock and the other apps answer as the person still, and the key stays", async () => {
        expect(await signOut(w, originOf("chat")).done).toBe(true);
        expect(w.personal("chat")).toBe("sign-in required");
        for (const app of ["home", "ex", "files"]) expect(w.personal(app), app).toBe("1,000 AURUM");
        expect(w.keys.has("alice")).toBe(true);
        expect(signedOutHere("alice")).toBe(false);
        expect(accountFor("ex")).toBe("alice");
    });

    it("A PAGE THAT IS NOT HOME'S CANNOT HAVE IT DONE: asked by any other app's page, signed in as the same account, no other app's session ends", async () => {
        for (const app of ["ex", "files", "tokens"]) {
            const asked = signOut(w, originOf(app));
            expect(await asked.done, app).toBe(true);
        }
        // (Each left its own. Home and chat, which did not ask, stand; alice's key is kept; she is not marked.)
        expect(w.personal("home")).toBe("1,000 AURUM");
        expect(w.personal("chat")).toBe("1,000 AURUM");
        expect(w.keys.has("alice")).toBe(true);
        expect(signedOutHere("alice")).toBe(false);
    });

    it("THE KEY STORE HAS AN APP ENTERED AS ANOTHER ACCOUNT than the record says: that session is the other account's and stands", async () => {
        // (The record says alice at `files`; the key store, which the token and the cookie go by, says bob.)
        const record = window.localStorage.getItem(RECORD)!;
        w.enter("files", "bob");
        window.localStorage.setItem(RECORD, record);
        expect(await signOut(w, originOf("home")).done).toBe(true);
        expect(w.personal("files")).toBe("7 AURUM");
        expect(w.personal("ex")).toBe("sign-in required");
    });

    it("AN APP WHOSE HOST DOES NOT ANSWER: not done, said to the sign-in pages by a note of that app; every other app's session is ended, the key is forgotten, and no token is left to enter that app with", async () => {
        w.down.add("chat");
        const asked = signOut(w, originOf("home"));
        expect(await asked.done).toBe(false);
        expect(asked.noted).toEqual(["chat"]);
        for (const app of ["home", "ex", "files"]) expect(w.personal(app), app).toBe("sign-in required");
        expect(w.keys.has("alice")).toBe(false);
        // (The token was given up at the node before the host was asked: its cookie, which could not be dropped, opens nothing.)
        expect(w.personal("chat")).toBe("sign-in required");
        expect(w.nodeTakes("alice")).toBe(false);
        expect(accountFor("chat") || undefined).toBeUndefined();
        expect(signedOutHere("alice")).toBe(true);
    });
});
