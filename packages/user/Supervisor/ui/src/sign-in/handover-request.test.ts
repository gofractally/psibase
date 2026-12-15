import { describe, expect, it } from "vitest";

import { KEPT_FOR_MS, adminReturn, askedNow, forgetRequest, handoverWords, isMaking, keepRequest, keptRequest, mentionsHandover, noteMaking, readHandoverRequest, returnAddress, returnNow, withoutHandover } from "./handover-request";

const ROOT = "net.example:8090";
const STATE = "q7Vd0hJm2r_x-AbCdEfGhIjKlMnOpQrStUvWxYz01234"; // 43 characters, as the admin page makes it
const ask = (change: Record<string, string | undefined> = {}, protocol = "https:", root = ROOT) => {
    const query = new URLSearchParams();
    const all: Record<string, string | undefined> = { handover: "prod", return: `https://x-admin.${ROOT}/`, state: STATE, ...change };
    for (const [name, value] of Object.entries(all)) if (value !== undefined) query.set(name, value);
    return readHandoverRequest(query, protocol, root);
};

describe("a request from the node's admin page for this passkey's keys for an account", () => {
    it("is taken when it is whole: an account, the admin page of this network, a value", () => {
        expect(ask()).toEqual({ account: "prod", back: `https://x-admin.${ROOT}/`, state: STATE });
        expect(adminReturn(ROOT)).toBe(`https://x-admin.${ROOT}/`);
    });

    // THE FAULT: the keys' block, and the person, sent to a page that is not this network's admin page.
    it("RETURN: anything but this network's admin page, to the character, is no request", () => {
        for (const back of [
            "https://evil.example/", // a foreign origin
            `http://x-admin.${ROOT}/`, // not https
            "https://x-admin.other.example:8090/", // the admin page of another network
            "https://x-admin.net.example/", // this network's name on another port
            `https://x-admin.${ROOT}.evil.example/`, // a name that only begins like it
            `https://x-admin.${ROOT}@evil.example/`, // the admin page's name as a user name
            `https://user:pw@x-admin.${ROOT}/`,
            `https://x-admin.${ROOT}/configuration`, // another path of the admin page
            `https://x-admin.${ROOT}//evil.example`,
            `https://x-admin.${ROOT}/?next=https://evil.example/`, // a query of its own
            `https://x-admin.${ROOT}/#keys=attacker`, // a fragment of its own
            `https://x-admin.${ROOT}`, // not the one path
            `https://X-ADMIN.${ROOT}/`,
            `//x-admin.${ROOT}/`,
            `https:\\\\x-admin.${ROOT}/`, // backslashes, which a browser reads as slashes
            `https://x-admin.${ROOT}\\@evil.example/`,
            `https://x-admin.net.example.:8090/`, // a trailing dot on the name
            `https://x-admin.${ROOT}./`,
            `https://supervisor.${ROOT}/`,
            "javascript:alert(1)",
            "",
        ])
            expect(ask({ return: back }), back).toBeUndefined();
    });
    it("a page that is not served over https takes no request", () => {
        expect(ask({ return: `http://x-admin.${ROOT}/` }, "http:")).toBeUndefined();
        expect(ask({}, "http:")).toBeUndefined();
    });

    // THE FAULT: a value that is not the admin page's plain token carried into the address that goes back
    // (more members of the fragment, another fragment).
    it("STATE: 16 to 64 characters of A-Z a-z 0-9 _ -, or it is no request", () => {
        for (const state of ["", "short", "a".repeat(15), "a".repeat(65), `${STATE.slice(0, 20)}&keys=x`, `${STATE.slice(0, 20)}#x`, `${STATE.slice(0, 20)} x`, `${STATE.slice(0, 20)}%26`, "ä".repeat(20)])
            expect(ask({ state }), state).toBeUndefined();
        expect(ask({ state: "a".repeat(16) })?.state).toBe("a".repeat(16));
        expect(ask({ state: "Z".repeat(64) })?.state).toBe("Z".repeat(64));
    });
    it("HANDOVER: an account's name, or it is no request", () => {
        for (const account of ["", "Prod", "1prod", "prod-", "a".repeat(19), "prod/../x", "prod name", "<b>"]) expect(ask({ handover: account }), account).toBeUndefined();
    });
    it("a request with a part missing, or a part given twice, is no request", () => {
        expect(ask({ handover: undefined })).toBeUndefined();
        expect(ask({ return: undefined })).toBeUndefined();
        expect(ask({ state: undefined })).toBeUndefined();
        const twice = new URLSearchParams({ handover: "prod", return: `https://x-admin.${ROOT}/`, state: STATE });
        twice.append("return", "https://evil.example/");
        expect(readHandoverRequest(twice, "https:", ROOT)).toBeUndefined();
    });

    it("THE ADDRESS THAT GOES BACK is the admin page's, with the block and the value in its fragment and nothing else", () => {
        const block = '{"account":"prod","owner":{"key":"30aa","seq":"0"},"active":{"key":"30bb","seq":"0"}}';
        const to = returnAddress(ask()!, block);
        expect(to.startsWith(`https://x-admin.${ROOT}/#keys=`)).toBe(true);
        const url = new URL(to);
        expect(`${url.origin}${url.pathname}${url.search}`).toBe(`https://x-admin.${ROOT}/`);
        const members = new URLSearchParams(url.hash.slice(1));
        expect([...members.keys()]).toEqual(["keys", "state"]);
        expect(members.get("keys")).toBe(block);
        expect(members.get("state")).toBe(STATE);
    });

    it("the request is taken out of an address, with nothing else of it", () => {
        const query = new URLSearchParams({ app: "tokens", handover: "prod", return: "https://evil.example/", state: "x", path: "/" });
        expect(mentionsHandover(query)).toBe(true);
        expect(mentionsHandover(new URLSearchParams({ handover: "prod" }))).toBe(true);
        expect(withoutHandover(query).toString()).toBe("app=tokens&path=%2F");
        // (`state` alone is another step's: a provider's sign-in comes back with one.)
        expect(mentionsHandover(new URLSearchParams({ state: "abc" }))).toBe(false);
        // THE FAULT: `return` taken for this request's by itself. It is the vault step's own parameter
        // (`step=vault&account=&return=`), which this page sends on: such a link is no request and is left whole.
        const vault = new URLSearchParams({ step: "vault", account: "alice", return: "https://home.net.example:8090/" });
        expect(mentionsHandover(vault)).toBe(false);
        expect(mentionsHandover(new URLSearchParams({ return: `https://x-admin.${ROOT}/`, state: STATE }))).toBe(false);
    });

    // THE FAULTS: what the tab keeps good for another account, for good, or for a return somewhere else.
    it("what the tab keeps while the step is reached gives the same request back: for that account, for ten minutes, for this network's admin page", () => {
        const held = new Map<string, string>();
        const store = { getItem: (k: string) => held.get(k) ?? null, setItem: (k: string, v: string) => void held.set(k, v), removeItem: (k: string) => void held.delete(k) };
        expect(keptRequest(store, "prod", 1000, "https:", ROOT)).toBeUndefined();
        keepRequest(store, ask()!, 1000);
        expect(keptRequest(store, "prod", 2000, "https:", ROOT)).toEqual(ask());
        expect(keptRequest(store, "mallory", 2000, "https:", ROOT)).toBeUndefined();
        expect(keptRequest(store, "prod", 1000 + KEPT_FOR_MS, "https:", ROOT)).toEqual(ask());
        expect(keptRequest(store, "prod", 1001 + KEPT_FOR_MS, "https:", ROOT)).toBeUndefined();
        expect(keptRequest(store, "prod", 2000, "http:", ROOT)).toBeUndefined();
        // (Whatever is in the tab's storage, the return is this network's admin page: nothing kept names it.)
        expect(JSON.parse([...held.values()][0])).toEqual({ account: "prod", state: STATE, at: 1000, making: false });
        held.set([...held.keys()][0], JSON.stringify({ account: "prod", state: "not a value", at: 1000 }));
        expect(keptRequest(store, "prod", 2000, "https:", ROOT)).toBeUndefined();
        keepRequest(store, ask()!, 1000);
        forgetRequest(store);
        expect(keptRequest(store, "prod", 2000, "https:", ROOT)).toBeUndefined();
    });

    // THE FAULTS: what the tab keeps left there after it is of no use: after the return, after ten minutes, after
    // the node stopped vouching for it.
    it("what the tab keeps is removed on the return, when it is too old, and when the node no longer says it is out", async () => {
        const held = new Map<string, string>();
        const store = { getItem: (k: string) => held.get(k) ?? null, setItem: (k: string, v: string) => void held.set(k, v), removeItem: (k: string) => void held.delete(k) };
        const node = (status: number) => async () => ({ status });
        // Still out: kept, and given.
        keepRequest(store, ask()!, 1000);
        expect(await askedNow(store, "prod", 2000, "https:", ROOT, node(204))).toEqual(ask());
        expect(held.size).toBe(1);
        // The node says it is not out (finished, replaced): removed.
        expect(await askedNow(store, "prod", 2000, "https:", ROOT, node(404))).toBeUndefined();
        expect(held.size).toBe(0);
        // Too old: removed, and the node is not what decides.
        keepRequest(store, ask()!, 1000);
        expect(await askedNow(store, "prod", 1001 + KEPT_FOR_MS, "https:", ROOT, node(204))).toBeUndefined();
        expect(held.size).toBe(0);
        // The return: removed as the address is made.
        keepRequest(store, ask()!, 1000);
        const to = returnNow(store, ask()!, "{}");
        expect(to.startsWith(`https://x-admin.${ROOT}/#keys=`)).toBe(true);
        expect(held.size).toBe(0);
    });

    // THE FAULT: a passkey made on every visit, so that the same person gets other keys each time.
    it("whether a passkey is being made for the request is noted with it, and gone with it", () => {
        const held = new Map<string, string>();
        const store = { getItem: (k: string) => held.get(k) ?? null, setItem: (k: string, v: string) => void held.set(k, v), removeItem: (k: string) => void held.delete(k) };
        expect(isMaking(store)).toBe(false);
        noteMaking(store);
        expect(isMaking(store)).toBe(false);
        keepRequest(store, ask()!, 1000);
        expect(isMaking(store)).toBe(false);
        noteMaking(store);
        expect(isMaking(store)).toBe(true);
        expect(keptRequest(store, "prod", 2000, "https:", ROOT)).toEqual(ask());
        // (A new request starts with the device asked again.)
        keepRequest(store, ask()!, 3000);
        expect(isMaking(store)).toBe(false);
        forgetRequest(store);
        expect(isMaking(store)).toBe(false);
    });

    it("the words: who asked, once, and where the button goes", () => {
        expect(handoverWords("prod", ROOT)).toEqual({ asked: "The node's admin page asked for prod's public keys", back: `Return to x-admin.${ROOT}`, start: "Continue with your passkey", make: "Make a passkey for prod" });
    });
});

describe("the node's word on a request", () => {
    it("is asked of the admin page's host of THIS page's network, with nothing of the visitor's, and only 204 is yes", async () => {
        const { NOT_FROM_ADMIN, isPending, pendingAddress } = await import("./handover-request");
        const request = { account: "prod", state: STATE };
        expect(pendingAddress(request, ROOT)).toBe(`https://x-admin.${ROOT}/handover/pending?account=prod&state=${STATE}`);
        const asked: { url: string; init: RequestInit }[] = [];
        const node = (status: number) => async (url: string, init: RequestInit) => {
            asked.push({ url, init });
            return { status };
        };
        expect(await isPending(request, ROOT, node(204))).toBe(true);
        expect(asked[0].url).toBe(`https://x-admin.${ROOT}/handover/pending?account=prod&state=${STATE}`);
        expect(asked[0].init.credentials).toBe("omit");
        // THE FAULT: any answer but the node's own yes taken for one (a page found, a redirect followed, an error).
        for (const status of [200, 201, 301, 304, 401, 404, 500]) expect(await isPending(request, ROOT, node(status)), String(status)).toBe(false);
        expect(
            await isPending(request, ROOT, async () => {
                throw new Error("no answer");
            }),
        ).toBe(false);
        expect(NOT_FROM_ADMIN).toBe("This request did not come from this node's admin page.");
    });

    // THE FAULT: the node that is asked chosen by the link (its `return`), so that a host of the link's own
    // answers 204 for the pair it made up.
    it("the host that is asked never comes from the request", async () => {
        const { isPending } = await import("./handover-request");
        const asked: string[] = [];
        const liar = async (url: string) => {
            asked.push(url);
            return { status: new URL(url).host === `x-admin.${ROOT}` ? 404 : 204 };
        };
        const forged = { account: "prod", state: STATE, back: "https://x-admin.evil.example/" };
        expect(await isPending(forged, ROOT, liar)).toBe(false);
        expect(asked.every((url) => new URL(url).host === `x-admin.${ROOT}`)).toBe(true);
    });
});
