import { describe, expect, it } from "vitest";

import { KEPT_FOR_MS, adminReturn, askedNow, forgetRequest, handoverWords, hasChosen, heldForKeys, isMaking, keepRequest, keptRequest, mentionsHandover, noteMaking, offersHandover, readHandoverRequest, returnAddress, returnNow, takeChosen, withoutHandover } from "./handover-request";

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
        for (const account of ["", "Prod", "prod-", "a".repeat(25), "prod/../x", "prod name", "<b>"]) expect(ask({ handover: account }), account).toBeUndefined();
    });
    // (gofractally/psibase#2845: an account's name by the tree's shared rule. One name that reads back from its number, one that is hashed, one of the longest.)
    it("THE PRODUCER OF A NODE WHOSE ACCOUNT'S NAME BEGINS WITH A DIGIT was told the request did not come from the node's admin page, and got no step for their keys: the request is taken; a hyphen at its end, two together or more than 24 characters is still no request", () => {
        for (const account of ["4you", "2fast4u-9", "4bcdefghijklmnopqrstuvwx"]) expect(ask({ handover: account }), account).toEqual({ account, back: `https://x-admin.${ROOT}/`, state: STATE });
        for (const account of ["4you-", "4--you", "4".repeat(25)]) expect(ask({ handover: account }), account).toBeUndefined();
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

    // THE FAULTS: a passkey made although the person chose to use one they have (or the other way about); the
    // keys sent back with no press for somebody who never chose on the hand-over's screen.
    it("what the person chose on the hand-over's screen is noted with the request, and gone with it", () => {
        const held = new Map<string, string>();
        const store = { getItem: (k: string) => held.get(k) ?? null, setItem: (k: string, v: string) => void held.set(k, v), removeItem: (k: string) => void held.delete(k) };
        noteMaking(store);
        expect([isMaking(store), hasChosen(store)]).toEqual([false, false]);
        keepRequest(store, ask()!, 1000);
        expect([isMaking(store), hasChosen(store)]).toEqual([false, false]);
        noteMaking(store, true);
        expect([isMaking(store), hasChosen(store)]).toEqual([true, true]);
        expect(keptRequest(store, "prod", 2000, "https:", ROOT)).toEqual(ask());
        // ("Use a passkey I already have", after a making that came to nothing: none is made.)
        noteMaking(store, false);
        expect([isMaking(store), hasChosen(store)]).toEqual([false, true]);
        // (A new request starts with nothing chosen.)
        keepRequest(store, ask()!, 3000);
        expect([isMaking(store), hasChosen(store)]).toEqual([false, false]);
        noteMaking(store, true);
        forgetRequest(store);
        expect([isMaking(store), hasChosen(store)]).toEqual([false, false]);
    });

    // THE FAULT: the automatic reading of the keys begun again on every load while the request is out: a person who
    // closes the passkey prompt is sent to the vault's page again, and again; and somebody who comes to the step
    // later in the same tab has the keys read and sent with no press.
    it("the choice carries ONE automatic reading: taken once it is spent, and the request itself stays", () => {
        const held = new Map<string, string>();
        const store = { getItem: (k: string) => held.get(k) ?? null, setItem: (k: string, v: string) => void held.set(k, v), removeItem: (k: string) => void held.delete(k) };
        expect(takeChosen(store)).toBe(false);
        keepRequest(store, ask()!, 1000);
        expect(takeChosen(store)).toBe(false);
        noteMaking(store, true);
        // (The load after the passkey was made: the reading is begun.)
        expect(takeChosen(store)).toBe(true);
        // (The load after that reading came back with nothing: nothing is begun; the step offers its press.)
        expect(takeChosen(store)).toBe(false);
        expect(hasChosen(store)).toBe(false);
        // (What was chosen, and the request, are as they were: a press on the offer still returns to the admin page.)
        expect(isMaking(store)).toBe(true);
        expect(keptRequest(store, "prod", 2000, "https:", ROOT)).toEqual(ask());
        // (A new press on the hand-over's screen carries one reading again.)
        noteMaking(store, false);
        expect(takeChosen(store)).toBe(true);
        expect(takeChosen(store)).toBe(false);
    });

    // THE FAULTS: the person asked for their passkey a second time to read keys the vault could work out from what
    // the first prompt unlocked; and keys read from what ANOTHER passkey unlocked earlier in this tab.
    it("the automatic reading uses what the passkey unlocked at the press, if the vault still keeps it and it is the session's passkey", async () => {
        const made = { guest: { publicKey: "02aa" }, handle: "h1" };
        const asked: string[] = [];
        const byHandle = (kept: Record<string, typeof made>) => async (handle: string) => (asked.push(handle), kept[handle]);
        // Kept, and the passkey the browser was just signed in with: that one, and no other is looked for.
        expect(await heldForKeys({ handle: "h1", byHandle: byHandle({ h1: made }), session: "02aa" })).toBe(made);
        expect(asked).toEqual(["h1"]);
        // No note of a handle in this tab: nothing, and the vault is not asked.
        asked.length = 0;
        expect(await heldForKeys({ handle: undefined, byHandle: byHandle({ h1: made }), session: "02aa" })).toBeUndefined();
        expect(asked).toEqual([]);
        // The vault no longer keeps it (past its time, or given up).
        expect(await heldForKeys({ handle: "h1", byHandle: byHandle({}), session: "02aa" })).toBeUndefined();
        // What another passkey unlocked: not the session's, so not used.
        expect(await heldForKeys({ handle: "h1", byHandle: byHandle({ h1: made }), session: "02bb" })).toBeUndefined();
        // The vault's frame did not answer: nothing, and the reading asks for the passkey as before.
        expect(await heldForKeys({ handle: "h1", byHandle: () => Promise.reject(new Error("no answer")), session: "02aa" })).toBeUndefined();
    });

    it("the words: who asked, the two buttons by what they do, the retry, and the return", () => {
        const words = handoverWords("prod", ROOT);
        expect([words.title, words.detail, words.returns, words.make, words.use, words.again, words.returning, words.ready]).toEqual(["Take prod with your passkey", "Make a passkey for prod on this device. You then return to the admin page to finish.", `Returns to x-admin.${ROOT}`, "Make a passkey for prod", "Use a passkey I already have", "Try again", "Returning to the admin page…", "prod's passkey is ready"]);
    });

    // THE FAULTS: buttons offered for an account a key already controls (a passkey made for nothing, or the keys of
    // a taken account asked for); buttons offered on a link the node does not vouch for.
    it("the buttons are offered only for a request the node vouches for, and never for an account a key controls", () => {
        expect(offersHandover(true, "none")).toBe(true);
        expect(offersHandover(true, "keyed")).toBe(false);
        expect(offersHandover(false, "none")).toBe(false);
        expect(offersHandover(false, "keyed")).toBe(false);
        // (A node that lets no visitor read the record: its word that its admin page asked is taken; the record is
        // read again with a session before any key is shown.)
        expect(offersHandover(true, "unreadable")).toBe(true);
        expect(offersHandover(false, "unreadable")).toBe(false);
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
