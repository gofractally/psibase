// Accounts that arrived at an app without passing the sign-in pages (arrived-list.ts): what the arriving frame
// notes, and how a sign-in page takes it up into records that are about ONE network.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { keyless } from "./arrive";
import { arrivedAt, noteArrival, recordArrival, settleArrivals } from "./arrived-list";

const DEVICE = "psibase.accounts.v1";
const NETWORK = "psibase.network.v1";
const SESSION = "psibase.guest-session.v1";
const THIS = "ab".repeat(32);
const OTHER = "cd".repeat(32);
const later = () => Math.floor(Date.now() / 1000) + 100;
const proof = () => ({ key: "3036", exp: later(), sig: "00" });
const device = () => JSON.parse(window.localStorage.getItem(DEVICE) ?? "null") as { accounts: { name: string }[]; apps: Record<string, string>; current: string } | null;

/** The node: its chain id, and a guest's session for a guest login. */
const node = (chain: string | undefined = THIS) =>
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string) =>
            String(url).endsWith("/common/chainid")
                ? { ok: chain !== undefined, json: async () => chain?.toUpperCase() }
                : { ok: true, json: async () => ({ access_token: "token-of-the-guest", guest: "g", exp: later() }) },
        ),
    );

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
        expect(document.cookie).not.toContain("ARRIVED=e");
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

    it("a page that forgets nothing marks a browser with no records and no network as this chain's (as the node says it, lower case)", async () => {
        node();
        noteArrival({ app: "home", account: "bob", credentialId: "" });
        await settleArrivals("/guest-login");
        expect(window.localStorage.getItem(NETWORK)).toBe(THIS);
        expect(device()?.current).toBe("bob");
    });
});

describe("the arriving frame, where its storage is the sign-in pages' own", () => {
    it("marks a browser that kept neither accounts nor a network as this chain's: the first sign-in page keeps the account", async () => {
        recordArrival({ app: "home", account: "bob", credentialId: "" }, undefined, THIS);
        expect(window.localStorage.getItem(NETWORK)).toBe(THIS);
        await forget();
        expect(device()?.accounts.map((a) => a.name)).toEqual(["bob"]);
    });

    it("leaves a network that is named, and records with none, for the sign-in page to judge", () => {
        window.localStorage.setItem(NETWORK, OTHER);
        recordArrival({ app: "home", account: "bob", credentialId: "" }, undefined, THIS);
        expect(window.localStorage.getItem(NETWORK)).toBe(OTHER);
        window.localStorage.clear();
        window.localStorage.setItem(DEVICE, JSON.stringify({ accounts: [{ name: "old" }] }));
        recordArrival({ app: "home", account: "bob", credentialId: "" }, undefined, THIS);
        expect(window.localStorage.getItem(NETWORK)).toBeNull();
    });

    it("writes no network where the node did not say which", () => {
        recordArrival({ app: "home", account: "bob", credentialId: "" }, undefined, undefined);
        expect(window.localStorage.getItem(NETWORK)).toBeNull();
        expect(device()?.current).toBe("bob");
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
