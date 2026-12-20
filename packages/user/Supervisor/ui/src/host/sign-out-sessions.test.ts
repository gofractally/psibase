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
//   - THE SUPERVISOR'S OWN HOST has a session too. A sign-in page that brings an account to the browser by its
//     passkey signs THIS host in as it (sign-in/device.ts `claimByName`, `syncAccounts`: `adoptFromVault("supervisor",
//     ...)`), one account at a time, and its record of which app is entered as whom does not list it (`bring`).
//   - A FRAME WHOSE STORAGE THE BROWSER KEEPS APART has a key store of its own and sees no record (`apart`): what
//     the sign-in pages' key store holds, this host's session among it, is out of its reach. The cookies are the
//     browser's, one set for both.
// What is under test is everything between the dock's page asking and those effects, and what a sign-in page then
// does with what the frame noted for it and with its own record's marks (../left-list.ts `takeUpLeft`, `endLeft`,
// `endOwn`, as sign-in/main.ts wires them).
import { beforeEach, describe, expect, it, vi } from "vitest";

import { endLeft, endOwn, forgetLeft, noteLeft, noteSignedOut, takeLeft, takeSignedOut, takeUpLeft } from "../left-list";
import { accountFor, appsEnteredAs, markSignedOut, rememberChoice, signedOutAccounts, signedOutHere } from "../sign-in/device";
import { serviceFromOrigin } from "./origin";
import { browserDoors, dropHostSession, endSession, endSessionAs, notes, signOutOf } from "./sign-out";

const MINE = "https://supervisor.net.test";
const originOf = (app: string) => `https://${app}.net.test`;
const RECORD = "psibase.accounts.v1";

/** What two key stores of one browser have in common: the node, the hosts' cookies, the vault's keys. */
type Same = { live: Map<string, string>; cookies: Map<string, string>; keys: Set<string>; down: Set<string>; count: { made: number } };

/** `same`: ANOTHER KEY STORE of the browser `same` is of, over the same node, cookies and vault. */
const world = (same?: Same) => {
    /** The node: the tokens it takes, and each account's figures. */
    const live = same?.live ?? new Map<string, string>();
    const figures: Record<string, string> = { alice: "1,000 AURUM", bob: "7 AURUM", carol: "0 AURUM" };
    /** The browser: each app host's session cookie; the vault's keys; the key store. */
    const cookies = same?.cookies ?? new Map<string, string>();
    const keys = same?.keys ?? new Set<string>();
    const entered = new Map<string, string>();
    const tokens = new Map<string, string>();
    /** The hosts that do not answer (a request to one fails). */
    const down = same?.down ?? new Set<string>();
    /** An app at which the key store's part never comes back: where the frame is when its tab is closed. */
    const stuck = { at: undefined as string | undefined };
    const count = same?.count ?? { made: 0 };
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
        same: { live, cookies, keys, down, count } as Same,
        cookies,
        keys,
        entered,
        tokens,
        down,
        stuck,
        /** A sign-in page's round, or this frame's for an app the dock shows: `app` is entered as `account`, and the record says so. */
        enter: (app: string, account: string) => {
            let token = tokens.get(`${account} ${app}`);
            if (!token) {
                if (!keys.has(account)) throw new Error("No key for this account");
                token = `token-${++count.made}`;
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
        /**
         * A sign-in page brings `account` to the browser by its passkey: the vault holds its key, and THE SUPERVISOR'S
         * OWN HOST is entered as it (the account that was there before gives its token up). The record lists the
         * account; its `apps` say nothing of this host.
         */
        bring: (account: string) => {
            keys.add(account);
            const before = entered.get("supervisor");
            if (before && before !== account) {
                const old = tokens.get(`${before} supervisor`);
                if (old) live.delete(old);
                tokens.delete(`${before} supervisor`);
            }
            let token = tokens.get(`${account} supervisor`);
            if (!token) {
                token = `token-${++count.made}`;
                live.set(token, account);
            }
            tokens.set(`${account} supervisor`, token);
            entered.set("supervisor", account);
            cookies.set("supervisor", token);
            const record = JSON.parse(window.localStorage.getItem(RECORD) ?? "{}") as { accounts?: { name: string }[]; apps?: Record<string, string>; current?: string };
            const accounts = [...(record.accounts ?? []).filter((a) => a.name !== account), { name: account, held: true }];
            window.localStorage.setItem(RECORD, JSON.stringify({ ...record, accounts, current: account }));
        },
        /** The token `app`'s host cookie holds now. */
        tokenAt: (app: string) => cookies.get(app),
        /** Whose the node says `token` is: nobody's, once it was given up. */
        whose: (token: string | undefined) => live.get(token ?? ""),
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
                if (app === stuck.at) await new Promise<never>(() => undefined);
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

/** The frame's sign-out for the page at `origin`, with the doors a document of the supervisor's origin has (host-entry.ts, main.ts). */
const signOut = (w: ReturnType<typeof world>, origin: string) =>
    signOutOf(
        origin,
        browserDoors(
            (of) => endSession(of, w.supervisor),
            (app, account) => endSessionAs(app, account, w.supervisor, undefined, MINE),
            forgetLeft,
            // (The vault forgets the account's key: Vault keystore.ts `ks/left` with the account.)
            async (_app, account) => void (account && w.keys.delete(account)),
            notes(noteLeft, noteSignedOut),
            () => undefined,
        ),
        MINE,
    );

/**
 * A sign-in page starts (sign-in/main.ts `start`), its key store being `w`: what was noted is taken up into its record,
 * and each such app's session is ended from its side; then this host's own, where its key store still has it as an
 * account its record marks as signed out. Answers the apps whose host kept its session.
 */
const signInPage = async (w: ReturnType<typeof world>) => {
    const standing = await endLeft(takeUpLeft({ entered: appsEnteredAs, leave: (app) => rememberChoice(app, undefined), mark: (account) => markSignedOut(account, true) }), {
        logout: (app) => w.supervisor.hostSignOut(originOf(app)),
        drop: (app) => dropHostSession(originOf(app)),
    });
    await endOwn({ signedOut: signedOutAccounts, entered: async () => w.entered.get("supervisor"), logout: () => w.supervisor.hostSignOut(MINE) }).catch(() => undefined);
    return standing;
};

describe("after Sign out in Home", () => {
    let w: ReturnType<typeof world>;
    beforeEach(() => {
        window.localStorage.clear();
        takeLeft();
        takeSignedOut();
        w = world();
        vi.stubGlobal("fetch", w.fetch);
        // ALICE is signed in at Home and has opened three apps; BOB, another account of this browser, is in a fourth.
        // (Each came by a sign-in page, with its passkey: bob first, then alice, whose the supervisor's own host then is.)
        w.bring("bob");
        w.bring("alice");
        for (const app of ["home", "ex", "chat", "files"]) w.enter(app, "alice");
        w.enter("tokens", "bob");
    });

    it("NO APP'S HOST ANSWERS AS THE PERSON WHO LEFT: the cookie of each is gone, the node takes none of that account's tokens, and the key store keeps none", async () => {
        // (Until then each answers a personal query as the person who is signed in.)
        for (const app of ["home", "ex", "chat", "files"]) expect(w.personal(app), app).toBe("1,000 AURUM");
        expect(await signOut(w, originOf("home"))).toBe(true);
        for (const app of ["home", "ex", "chat", "files"]) {
            expect(w.personal(app), app).toBe("sign-in required");
            expect(w.cookies.has(app), app).toBe(false);
            expect(w.tokens.has(`alice ${app}`), app).toBe(false);
            expect(w.entered.has(app), app).toBe(false);
        }
        expect(w.nodeTakes("alice")).toBe(false);
        expect(w.keys.has("alice")).toBe(false);
        // (All were ended here: nothing is left for a sign-in page to do.)
        expect(takeLeft()).toEqual([]);
    });

    it("NOR DOES THE SUPERVISOR'S OWN HOST, which no record lists: until then it answers as the person; after, its cookie is gone, the token that cookie held is nobody's at the node, and the key store keeps none for it", async () => {
        // (The record says nothing of this host, as the sign-in pages leave it.)
        expect(Object.keys(JSON.parse(window.localStorage.getItem(RECORD)!).apps)).not.toContain("supervisor");
        expect(w.personal("supervisor")).toBe("1,000 AURUM");
        const held = w.tokenAt("supervisor");
        expect(w.whose(held)).toBe("alice");
        expect(await signOut(w, originOf("home"))).toBe(true);
        expect(w.personal("supervisor")).toBe("sign-in required");
        expect(w.cookies.has("supervisor")).toBe(false);
        expect(w.whose(held)).toBeUndefined();
        expect(w.tokens.has("alice supervisor")).toBe(false);
        expect(w.entered.has("supervisor")).toBe(false);
        // (Nor is it left noted, or written into the record as an app that was left.)
        expect(takeLeft()).toEqual([]);
        expect(Object.keys(JSON.parse(window.localStorage.getItem(RECORD)!).apps)).not.toContain("supervisor");
    });

    it("THE SAME WHERE THIS FRAME SEES NO RECORD (its storage kept apart): the supervisor's own host is ended as the account the key store said the dock was entered as", async () => {
        window.localStorage.removeItem(RECORD);
        const held = w.tokenAt("supervisor");
        expect(await signOut(w, originOf("home"))).toBe(true);
        expect(w.personal("supervisor")).toBe("sign-in required");
        expect(w.cookies.has("supervisor")).toBe(false);
        expect(w.whose(held)).toBeUndefined();
        // (The dock and the account are noted for the sign-in pages, as before; this host is not.)
        expect(takeLeft()).toEqual(["home"]);
        expect(takeSignedOut()).toEqual(["alice"]);
    });

    it("THE SUPERVISOR'S OWN HOST IS ANOTHER ACCOUNT'S (the one a sign-in page brought last): that session is not the one that leaves, and stands", async () => {
        w.bring("bob");
        const held = w.tokenAt("supervisor");
        expect(await signOut(w, originOf("home"))).toBe(true);
        expect(w.personal("supervisor")).toBe("7 AURUM");
        expect(w.tokenAt("supervisor")).toBe(held);
        expect(w.whose(held)).toBe("bob");
        expect(w.entered.get("supervisor")).toBe("bob");
        // (And alice has no session left anywhere: her token for this host was given up when bob took her place.)
        expect(w.nodeTakes("alice")).toBe(false);
        expect(takeLeft()).toEqual([]);
    });

    it("THE SUPERVISOR'S OWN HOST DOES NOT ANSWER: not done; the token is given up at the node all the same, the host stays noted, and a sign-in page ends its session once it answers", async () => {
        w.down.add("supervisor");
        const held = w.tokenAt("supervisor");
        expect(await signOut(w, originOf("home"))).toBe(false);
        for (const app of ["home", "ex", "chat", "files"]) expect(w.personal(app), app).toBe("sign-in required");
        expect(w.cookies.get("supervisor")).toBe(held);
        expect(w.whose(held)).toBeUndefined();
        // The sign-in page the dock's page then visits: the host still does not answer, and it is noted again.
        expect(await signInPage(w)).toEqual(["supervisor"]);
        expect(w.cookies.has("supervisor")).toBe(true);
        // The next one, the host answering: its cookie is gone, and nothing is noted any more.
        w.down.delete("supervisor");
        expect(await signInPage(w)).toEqual([]);
        expect(w.cookies.has("supervisor")).toBe(false);
        expect(w.entered.has("supervisor")).toBe(false);
        expect(takeLeft()).toEqual([]);
        // (Bob's app, which none of this was about, is as it was.)
        expect(w.personal("tokens")).toBe("7 AURUM");
    });

    /**
     * THE FRAME UNDER HOME'S PAGE WHERE THE BROWSER KEEPS A FRAMED ORIGIN'S STORAGE APART: a key store of its own, which
     * the vault's word entered at the dock as alice and which never heard of this host; no record. `page()`: a sign-in
     * page is opened, which has the record and the key store the sign-in pages always had (`w`).
     */
    const apart = () => {
        const record = window.localStorage.getItem(RECORD)!;
        const frame = world(w.same);
        frame.enter("home", "alice");
        window.localStorage.removeItem(RECORD);
        return {
            frame,
            page: () => {
                window.localStorage.setItem(RECORD, record);
                return signInPage(w);
            },
        };
    };

    it("THE FRAME'S KEY STORE IS NOT THE SIGN-IN PAGES' (kept apart): the frame has this host drop its cookie and cannot give up a token it does not hold; THE NEXT SIGN-IN PAGE GIVES IT UP, and from then the node takes nothing of the account that left", async () => {
        const held = w.tokenAt("supervisor");
        const { frame, page } = apart();
        expect(await signOut(frame, originOf("home"))).toBe(true);
        expect(w.personal("supervisor")).toBe("sign-in required");
        // (As far as the frame reaches: the token is in the sign-in pages' key store, and the node takes it still.)
        expect(w.whose(held)).toBe("alice");
        expect(w.tokens.get("alice supervisor")).toBe(held);
        expect(await page()).toEqual([]);
        expect(w.whose(held)).toBeUndefined();
        expect(w.tokens.has("alice supervisor")).toBe(false);
        expect(w.entered.has("supervisor")).toBe(false);
        expect(w.nodeTakes("alice")).toBe(false);
        // (Bob, whom none of this was about, is as he was.)
        expect(w.personal("tokens")).toBe("7 AURUM");
        expect(w.nodeTakes("bob")).toBe(true);
    });

    it("KEPT APART, AND THE SIGN-IN PAGES' KEY STORE HAS THIS HOST AS ANOTHER ACCOUNT (the one brought last): the sign-in page leaves that account's token and its entry as they are", async () => {
        w.bring("bob");
        const held = w.tokenAt("supervisor");
        const { frame, page } = apart();
        expect(await signOut(frame, originOf("home"))).toBe(true);
        // (The frame, which cannot tell whose this host's cookie is, had it dropped: nobody is signed in MORE by that.)
        expect(w.cookies.has("supervisor")).toBe(false);
        expect(await page()).toEqual([]);
        expect(signedOutHere("alice")).toBe(true);
        expect(w.entered.get("supervisor")).toBe("bob");
        expect(w.tokens.get("bob supervisor")).toBe(held);
        expect(w.whose(held)).toBe("bob");
    });

    it("AN ACCOUNT THE RECORD MARKS AS SIGNED OUT, WITH NOTHING NOTED (it signed out before this host's session was ended with it): the next sign-in page ends this host's session, by the mark and its key store alone", async () => {
        const held = w.tokenAt("supervisor");
        markSignedOut("alice", true);
        expect(await signInPage(w)).toEqual([]);
        expect(w.personal("supervisor")).toBe("sign-in required");
        expect(w.cookies.has("supervisor")).toBe(false);
        expect(w.whose(held)).toBeUndefined();
        expect(w.tokens.has("alice supervisor")).toBe(false);
        expect(w.entered.has("supervisor")).toBe(false);
    });

    it("NOBODY IS MARKED: a sign-in page leaves this host's session as it is", async () => {
        const held = w.tokenAt("supervisor");
        expect(await signInPage(w)).toEqual([]);
        expect(w.personal("supervisor")).toBe("1,000 AURUM");
        expect(w.tokenAt("supervisor")).toBe(held);
        expect(w.entered.get("supervisor")).toBe("alice");
    });

    it("THIS HOST DOES NOT ANSWER THE SIGN-IN PAGE: nothing is forgotten, and the next sign-in page ends it (no note is needed: the mark and the key store say it again)", async () => {
        markSignedOut("alice", true);
        w.down.add("supervisor");
        expect(await signInPage(w)).toEqual([]);
        expect(w.entered.get("supervisor")).toBe("alice");
        expect(w.cookies.has("supervisor")).toBe(true);
        expect(takeLeft()).toEqual([]);
        w.down.delete("supervisor");
        expect(await signInPage(w)).toEqual([]);
        expect(w.entered.has("supervisor")).toBe(false);
        expect(w.tokens.has("alice supervisor")).toBe(false);
        expect(w.cookies.has("supervisor")).toBe(false);
    });

    it("A SECOND PERSON WHO THEN SIGNS IN IS SHOWN NONE OF THE FIRST PERSON'S FIGURES: not at an app the first one had open, under Home or at its own address, and no sign-in page enters one as the first again", async () => {
        await signOut(w, originOf("home"));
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
        await signOut(w, originOf("home"));
        expect(w.personal("tokens")).toBe("7 AURUM");
        expect(w.entered.get("tokens")).toBe("bob");
        expect(w.nodeTakes("bob")).toBe(true);
        expect(w.keys.has("bob")).toBe(true);
        expect(accountFor("tokens")).toBe("bob");
        expect(signedOutHere("bob")).toBe(false);
    });

    it("AN APP'S OWN \"Log out\" LEAVES THAT APP ONLY: the dock and the other apps answer as the person still, and the key stays", async () => {
        expect(await signOut(w, originOf("chat"))).toBe(true);
        expect(w.personal("chat")).toBe("sign-in required");
        // (The supervisor's own host among them: an app's "Log out" is not the person's sign-out.)
        for (const app of ["home", "ex", "files", "supervisor"]) expect(w.personal(app), app).toBe("1,000 AURUM");
        expect(w.keys.has("alice")).toBe(true);
        expect(signedOutHere("alice")).toBe(false);
        expect(accountFor("ex")).toBe("alice");
    });

    it("A PAGE THAT IS NOT HOME'S CANNOT HAVE IT DONE: asked by any other app's page, signed in as the same account, no other app's session ends", async () => {
        for (const app of ["ex", "files", "tokens"]) {
            expect(await signOut(w, originOf(app)), app).toBe(true);
        }
        // (Each left its own. Home and chat, which did not ask, stand, and so does the supervisor's own host; alice's key is kept; she is not marked.)
        expect(w.personal("home")).toBe("1,000 AURUM");
        expect(w.personal("chat")).toBe("1,000 AURUM");
        expect(w.personal("supervisor")).toBe("1,000 AURUM");
        expect(w.keys.has("alice")).toBe(true);
        expect(signedOutHere("alice")).toBe(false);
    });

    it("THE KEY STORE HAS AN APP ENTERED AS ANOTHER ACCOUNT than the record says: that session is the other account's and stands", async () => {
        // (The record says alice at `files`; the key store, which the token and the cookie go by, says bob.)
        const record = window.localStorage.getItem(RECORD)!;
        w.enter("files", "bob");
        window.localStorage.setItem(RECORD, record);
        expect(await signOut(w, originOf("home"))).toBe(true);
        expect(w.personal("files")).toBe("7 AURUM");
        expect(w.personal("ex")).toBe("sign-in required");
    });

    it("AN APP WHOSE HOST DOES NOT ANSWER: not done; every other app's session is ended, the key is forgotten, and no token is left to enter that app with; the app stays noted, and a sign-in page ends its session once the host answers", async () => {
        w.down.add("chat");
        expect(await signOut(w, originOf("home"))).toBe(false);
        for (const app of ["home", "ex", "files"]) expect(w.personal(app), app).toBe("sign-in required");
        expect(w.keys.has("alice")).toBe(false);
        // (The token was given up at the node before the host was asked: its cookie, which could not be dropped, opens nothing.)
        expect(w.cookies.has("chat")).toBe(true);
        expect(w.personal("chat")).toBe("sign-in required");
        expect(w.nodeTakes("alice")).toBe(false);
        expect(accountFor("chat") || undefined).toBeUndefined();
        expect(signedOutHere("alice")).toBe(true);
        // The sign-in page the dock's page then visits: the host still does not answer, and the app is noted again.
        expect(await signInPage(w)).toEqual(["chat"]);
        expect(w.cookies.has("chat")).toBe(true);
        // The next one, the host answering: its cookie is gone, and nothing is noted any more.
        w.down.delete("chat");
        expect(await signInPage(w)).toEqual([]);
        expect(w.cookies.has("chat")).toBe(false);
        expect(w.entered.has("chat")).toBe(false);
        expect(takeLeft()).toEqual([]);
        // (Bob's app, which none of this was about, is as it was.)
        expect(w.personal("tokens")).toBe("7 AURUM");
    });

    it("THE TAB IS CLOSED WHILE IT IS AT WORK: the key is forgotten and nobody is entered anywhere by the record already; the apps it had not reached answer as the person until a sign-in page is opened, which ends them before anybody signs in", async () => {
        w.stuck.at = "chat";
        void signOut(w, originOf("home"));
        for (let i = 0; i < 50; ++i) await Promise.resolve();
        // (Where it was: `home` and `ex` ended; `chat` being ended, `files` not reached.)
        expect(w.personal("ex")).toBe("sign-in required");
        expect(w.keys.has("alice")).toBe(false);
        expect(signedOutHere("alice")).toBe(true);
        for (const app of ["home", "ex", "chat", "files"]) expect(accountFor(app) || undefined, app).toBeUndefined();
        expect(w.personal("chat")).toBe("1,000 AURUM");
        expect(w.personal("files")).toBe("1,000 AURUM");
        // (Nor the supervisor's own host, which comes last.)
        expect(w.personal("supervisor")).toBe("1,000 AURUM");
        // The sign-in page, which whoever signs in next passes first.
        w.stuck.at = undefined;
        expect(await signInPage(w)).toEqual([]);
        for (const app of ["home", "ex", "chat", "files", "supervisor"]) expect(w.personal(app), app).toBe("sign-in required");
        expect(w.nodeTakes("alice")).toBe(false);
        expect(w.personal("tokens")).toBe("7 AURUM");
        expect(accountFor("tokens")).toBe("bob");
    });

    it("MORE APPS THAN THE NOTE HOLDS, and the first of them could not be ended: it is among those noted for the sign-in pages all the same", async () => {
        const many = Array.from({ length: 18 }, (_, i) => `app${String.fromCharCode(97 + i)}`);
        for (const app of many) w.enter(app, "alice");
        w.down.add("ex");
        expect(await signOut(w, originOf("home"))).toBe(false);
        expect(takeLeft()).toEqual(["ex"]);
    });
});
