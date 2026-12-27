// Accounts that arrived at an app without passing the sign-in pages (arrived-list.ts): what the arriving frame
// notes, and how a sign-in page takes it up into records that are about ONE network.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { keyless } from "./arrive";

import { arrivedAt, forgetArrival, forgetArrivals, keepArrival, noteArrival, recordArrival, settleArrivals } from "./arrived-list";
import { leftIn } from "./host/sign-out";

const DEVICE = "psibase.accounts.v1";
const NETWORK = "psibase.network.v1";
const SESSION = "psibase.guest-session.v1";
const THIS = "ab".repeat(32);
const OTHER = "cd".repeat(32);
const later = () => Math.floor(Date.now() / 1000) + 100;
const proof = () => ({ key: "3036", exp: later(), sig: "00" });
const device = () => JSON.parse(window.localStorage.getItem(DEVICE) ?? "null") as { accounts: { name: string }[]; apps: Record<string, string>; current: string } | null;

/** The node: a guest's session for a guest login. */
const node = () => vi.stubGlobal("fetch", vi.fn(async () => ({ ok: true, json: async () => ({ access_token: "token-of-the-guest", guest: "g", exp: later() }) })));

/** What a sign-in page does of records that name another network, or none (sign-in/main.ts `forgetOtherNetwork`). */
const forget = async () => {
    if (window.localStorage.getItem(NETWORK) !== THIS) {
        window.localStorage.removeItem(DEVICE);
        window.localStorage.removeItem(SESSION);
        window.localStorage.setItem(NETWORK, THIS);
    }
};

beforeEach(() => {
    window.localStorage.clear();
    document.cookie = "ARRIVED=; Path=/; Max-Age=0";
});
afterEach(() => vi.unstubAllGlobals());

describe("an account that arrived, taken up by the first sign-in page of a browser that kept nothing (a sign-up from an invite's link)", () => {
    it("is recorded AFTER the page has forgotten what is not of this network, and so is not among what is forgotten", async () => {
        node();
        // (The arriving frame keeps the guest's session where the pages keep theirs, and no network.)
        window.localStorage.setItem(SESSION, JSON.stringify({ token: "of-the-frame", exp: later() }));
        noteArrival({ app: "home", account: "bob", credentialId: "cred", proof: proof() });
        const settled = await settleArrivals("/guest-login", forget);
        expect(device()?.accounts.map((a) => a.name)).toEqual(["bob"]);
        expect(device()?.apps).toEqual({ home: "bob" });
        expect(device()?.current).toBe("bob");
        expect(JSON.parse(window.localStorage.getItem(SESSION)!).token).toBe("token-of-the-guest");
        expect(settled.map((a) => `${a.account}@${a.app}`)).toEqual(["bob@home"]);
        // The page's own forgetting, which comes again later in its start, finds nothing to forget.
        await forget();
        expect(device()?.accounts.map((a) => a.name)).toEqual(["bob"]);
        // (The note is gone: the cookie is not there, or is there with nothing in it.)
        expect(document.cookie).not.toMatch(/ARRIVED=[^;]/);
    });

    it("records of ANOTHER network are forgotten first; the arrival stays", async () => {
        node();
        window.localStorage.setItem(NETWORK, OTHER);
        window.localStorage.setItem(DEVICE, JSON.stringify({ accounts: [{ name: "old" }], apps: { home: "old" }, current: "old" }));
        noteArrival({ app: "home", account: "bob", credentialId: "", proof: proof() });
        await settleArrivals("/guest-login", forget);
        expect(device()?.accounts.map((a) => a.name)).toEqual(["bob"]);
        expect(window.localStorage.getItem(NETWORK)).toBe(THIS);
    });

    it("the forgetting is not run where nothing arrived", async () => {
        node();
        const first = vi.fn(async () => undefined);
        expect(await settleArrivals("/guest-login", first)).toEqual([]);
        expect(first).not.toHaveBeenCalled();
    });

    it("a page that forgets nothing (the switching page) records the arrival and judges no network", async () => {
        node();
        noteArrival({ app: "home", account: "bob", credentialId: "" });
        await settleArrivals("/guest-login");
        expect(window.localStorage.getItem(NETWORK)).toBeNull();
        expect(device()?.current).toBe("bob");
    });
});

describe("the arriving frame, where its storage is the sign-in pages' own", () => {
    it("records the account at once, with the guest's session, and says nothing of which network the records are about (the sign-in pages judge that)", () => {
        recordArrival({ app: "home", account: "bob", credentialId: "cred" }, { token: "t", guest: "g", exp: later(), publicKey: "k" });
        expect(device()?.apps).toEqual({ home: "bob" });
        expect(JSON.parse(window.localStorage.getItem(SESSION)!).token).toBe("t");
        expect(window.localStorage.getItem(NETWORK)).toBeNull();
        // (And no note is left for a sign-in page to take up a second time.)
        expect(document.cookie).not.toMatch(/ARRIVED=[^;]/);
    });

    // (gofractally/psibase#3409. The vault's own page makes an account only of a name it has no vault for, so the
    // account of an arrival was made in that very visit; an entry of its name that the record still marks as signed
    // out of the dock is an older account's, and is replaced whole.)
    it("THE ARRIVAL'S ENTRY IS WRITTEN ANEW: a mark \"signed out of the dock\" on an entry of the same name is gone with the rest of it, and another account's mark stays", () => {
        const marked = (name: string) => ({ name, ownerSeq: "3", activeSeq: "4", held: true, credentialId: "older", signedOut: true });
        window.localStorage.setItem(DEVICE, JSON.stringify({ accounts: [marked("bob"), marked("alice")], apps: {}, current: "alice" }));
        recordArrival({ app: "home", account: "bob", credentialId: "cred" });
        expect(device()?.accounts).toEqual([marked("alice"), { name: "bob", ownerSeq: "0", activeSeq: "0", held: true, credentialId: "cred" }]);
    });
});

describe("who needs no second sign-in at an app (`arrivedAt`)", () => {
    const settled = [{ app: "home", account: "bob", credentialId: "" }];
    it("the account that arrived, at the app it arrived at, and nobody and nowhere else", () => {
        expect(arrivedAt(settled, "home", "bob")).toBe(true);
        expect(arrivedAt(settled, "tokens", "bob")).toBe(false);
        expect(arrivedAt(settled, "home", "alice")).toBe(false);
        expect(arrivedAt([], "home", "bob")).toBe(false);
    });
});

describe("an account that arrived where the app's pages have no keys of it (arrive.ts `keyless`)", () => {
    it("the vault's frame keeps its storage apart and holds no grant of the account: the round by the sign-in page places them", () => {
        expect(keyless({ partition: true, accounts: [] }, "bob")).toBe(true);
        expect(keyless({ partition: true, accounts: ["alice"] }, "bob")).toBe(true);
        expect(keyless({ partition: true }, "bob")).toBe(true);
    });

    it("not where the frame holds the account's grant (a sign-up that began at the app's own page), nor where the vault's own storage is seen", () => {
        expect(keyless({ partition: true, accounts: ["alice", "bob"] }, "bob")).toBe(false);
        expect(keyless({ partition: false, accounts: [] }, "bob")).toBe(false);
        expect(keyless({ accounts: [] }, "bob")).toBe(false);
        expect(keyless(undefined, "bob")).toBe(false);
    });
});

describe("what the arriving frame keeps of an arrival (keepArrival)", () => {
    // (ONE reading of the cookies: a cookie just cleared with Max-Age=0 is still listed, empty, until the clock's next
    // millisecond in this test DOM, so two readings either side of that edge disagree and said "still noted".)
    const noted = () => {
        const cookies = document.cookie;
        return cookies.includes("ARRIVED=") && !/ARRIVED=(;|$)/.test(cookies);
    };
    const rows = () => (JSON.parse(window.localStorage.getItem(DEVICE) ?? "null") as { accounts: Record<string, unknown>[] } | null)?.accounts ?? null;
    const ENTRY = { name: "bob", ownerSeq: "0", activeSeq: "0", held: true, credentialId: "cred" };

    it("UNDER THE DOCK'S PAGE, storage kept apart: the account is in this frame's list (the accounts screen the dock frames reads it), AND THE NOTE IS STILL THERE for a sign-in page of its own", () => {
        keepArrival({ app: "home", account: "bob", credentialId: "cred", proof: proof() }, true, true);
        expect(rows()).toEqual([ENTRY]);
        expect(device()).toMatchObject({ apps: { home: "bob" }, current: "bob" });
        expect(noted()).toBe(true);
        // (No session of the guest's is put there by this: the frame keeps its own, and the note's login is unexchanged.)
        expect(window.localStorage.getItem(SESSION)).toBeNull();
    });
    it("THE SIGN-IN PAGE THAT THEN SETTLES THE NOTE, where its storage is this same one, writes THE SAME ENTRY: one row for the account, not two", async () => {
        node();
        window.localStorage.setItem(NETWORK, THIS);
        keepArrival({ app: "home", account: "bob", credentialId: "cred", proof: proof() }, true, true);
        keepArrival({ app: "home", account: "bob", credentialId: "cred", proof: proof() }, true, true);
        const before = rows();
        expect(await settleArrivals("https://transact.example/guest-login", forget)).toHaveLength(1);
        expect(rows()).toEqual(before);
        expect(rows()).toEqual([ENTRY]);
        expect(noted()).toBe(false);
    });
    it("under ANOTHER APP'S page, kept apart: noted, and nothing there says which accounts the browser has", () => {
        keepArrival({ app: "tokens", account: "bob", credentialId: "cred", proof: proof() }, true, false);
        expect(rows()).toBeNull();
        expect(noted()).toBe(true);
    });
    it("NOT kept apart: recorded at once with the guest's session, and no note", () => {
        keepArrival({ app: "home", account: "bob", credentialId: "cred" }, false, true, { token: "t", guest: "g", exp: later(), publicKey: "3036" });
        expect(rows()).toEqual([ENTRY]);
        expect(noted()).toBe(false);
        expect(JSON.parse(window.localStorage.getItem(SESSION) ?? "{}")).toMatchObject({ token: "t" });
    });
});

describe("signing out of the browser while an arrival's note is still waiting", () => {
    it("THE NOTE GOES: the next sign-in page takes nothing up, and the account is not listed again", async () => {
        node();
        window.localStorage.setItem(NETWORK, THIS);
        keepArrival({ app: "home", account: "bob", credentialId: "cred", proof: proof() }, true, true);
        // ("Sign out of this browser": the list goes, and the note with it.)
        window.localStorage.removeItem(DEVICE);
        forgetArrivals();
        expect(await settleArrivals("https://transact.example/guest-login", forget)).toEqual([]);
        expect(device()).toBeNull();
    });
});

describe("signing out of the dock minutes after a sign-up, while the arrival's note is still waiting (a browser that keeps frames apart)", () => {
    const signedOut = () => window.localStorage.setItem(DEVICE, leftIn(window.localStorage.getItem(DEVICE)!, "home", "bob")!);
    it("THE NOTE OF THE ACCOUNT GOES WITH THE SIGN-OUT: the next sign-in page takes nothing up, the account stays listed as signed out and Home is entered as nobody", async () => {
        node();
        window.localStorage.setItem(NETWORK, THIS);
        keepArrival({ app: "home", account: "bob", credentialId: "cred", proof: proof() }, true, true);
        signedOut();
        forgetArrival("home", "bob");
        const settled = await settleArrivals("https://transact.example/guest-login", forget);
        expect(settled).toEqual([]);
        expect(arrivedAt(settled, "home", "bob")).toBe(false);
        expect(device()!.apps.home).toBe("");
        expect((device()!.accounts as { name: string; signedOut?: boolean }[]).find((a) => a.name === "bob")?.signedOut).toBe(true);
    });
    it("WITHOUT THAT the sign-in page would enter Home as the account again, with no sign-in: what the fix prevents", async () => {
        node();
        window.localStorage.setItem(NETWORK, THIS);
        keepArrival({ app: "home", account: "bob", credentialId: "cred", proof: proof() }, true, true);
        signedOut();
        const settled = await settleArrivals("https://transact.example/guest-login", forget);
        expect(arrivedAt(settled, "home", "bob")).toBe(true);
        expect(device()!.apps.home).toBe("bob");
    });
    it("the account's note at ANOTHER app goes too, and another account's note at another app stays", async () => {
        node();
        window.localStorage.setItem(NETWORK, THIS);
        noteArrival({ app: "chat", account: "bob", credentialId: "c1" });
        noteArrival({ app: "chat", account: "carol", credentialId: "c2" });
        noteArrival({ app: "home", account: "dave", credentialId: "c3" });
        forgetArrival("home", "bob");
        expect((await settleArrivals("https://transact.example/guest-login", forget)).map((a) => `${a.app}:${a.account}`)).toEqual(["chat:carol"]);
    });
    it("another app's own log out drops the notes of that app only", async () => {
        node();
        window.localStorage.setItem(NETWORK, THIS);
        noteArrival({ app: "chat", account: "bob", credentialId: "c1" });
        noteArrival({ app: "home", account: "bob", credentialId: "c1" });
        forgetArrival("chat");
        expect((await settleArrivals("https://transact.example/guest-login", forget)).map((a) => `${a.app}:${a.account}`)).toEqual(["home:bob"]);
    });
});

// THE APP AN ACCOUNT ARRIVED AT IS AN APP, BY THE TREE'S SHARED RULE (gofractally/psibase#2845; `appNamePattern`: a
// letter first), as the arriving frame holds it (arrive.ts). The account is an account's: it may begin with a digit.
describe("the app of an arrival, by the tree's shared rule for an app's name (#2845)", () => {
    const LONGEST = "abcdefghijklmnopqrstuvwx";
    const NOT_APPS = ["4app", "app-", "a--pp", `${LONGEST}y`, ""];
    const noted = (app: string, account: string) => `ARRIVED=${btoa(JSON.stringify([{ app, account, credentialId: "" }])).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "")}; Path=/; SameSite=Strict; Max-Age=300`;
    it("what is no app's name was noted as the app an account arrived at (a digit first): nothing is noted for it, nor for a hyphen at its end, two together, more than 24 characters or none; an app of the longest name, and an account whose name begins with a digit, are noted as ever", async () => {
        node();
        for (const app of NOT_APPS) {
            noteArrival({ app, account: "bob", credentialId: "" });
            // (No note at all: the cookie is not there, or is there with nothing in it.)
            expect(document.cookie, app).not.toMatch(/ARRIVED=[^;]/);
        }
        noteArrival({ app: LONGEST, account: "4you", credentialId: "" });
        expect((await settleArrivals("/guest-login")).map((a) => `${a.account}@${a.app}`)).toEqual([`4you@${LONGEST}`]);
    });
    it("a note that names what is no app's name (a digit first) was taken up by the next sign-in page, and the account chosen for it: it is not taken up, nor is one with a hyphen at its end, two together, more than 24 characters or none; a note of an app of the longest name is, as ever", async () => {
        node();
        for (const app of NOT_APPS) {
            document.cookie = noted(app, "bob");
            expect({ settled: await settleArrivals("/guest-login"), kept: device() }, app).toEqual({ settled: [], kept: null });
        }
        document.cookie = noted(LONGEST, "4you");
        expect({ settled: (await settleArrivals("/guest-login")).map((a) => `${a.account}@${a.app}`), apps: device()?.apps }).toEqual({ settled: [`4you@${LONGEST}`], apps: { [LONGEST]: "4you" } });
    });
});
