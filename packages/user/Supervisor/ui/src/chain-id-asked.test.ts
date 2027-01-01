// THE CHAIN'S ID IS ASKED OF THE NODE ITSELF, BY EACH ASKER OF THIS ORIGIN (host/chain-id.ts says why): the request
// says `no-store`, so that no answer the browser kept from before is handed over in the node's place. And each
// asker whose page pushes tells the page's notes of what it sends which chain they are of (host/signed-log.ts
// `notesOf`), as the node wrote the id.
//
// What is played is the browser's `fetch` itself: the address each request for the id left for, and what it said of
// the browser's cache. (sign-in/device.ts `enteredHereAs`: sign-in/entered-here.test.ts. The Vault's askers: the
// Vault's own tests.)
import { beforeEach, describe, expect, it, vi } from "vitest";

import { askChainId } from "./host/chain-id";
import { dropHeld, heldNotes, noteSending, notesOf, setFold } from "./host/signed-log";
import { fetchChainId } from "./sign-in/passkey";
import { heldName } from "./test/held-name";

// (What the legacy frame's module loads beside its question is not this test's.)
vi.mock("./component-loading", () => ({ loadBasic: async () => ({ exports: "the parser" }) }));

/** The id as a node writes it: 32 bytes, in capitals. */
const ID = "0A1B2C3D4E5F60718293A4B5C6D7E8F900112233445566778899AABBCCDDEEFF";

/** Each request for the chain's id, in order: what it said of the browser's cache. */
const asked: (RequestCache | undefined)[] = [];
/** What the node answers the question with. */
let node: { ok: boolean; status: number; id: unknown };

/** A module is loaded by an address of its own where it asks once for a page. */
let loads = 0;

/** The chain the next note of this page names (undefined: none; the page was not told). */
const noted = () => noteSending(Uint8Array.of(1, 2, 3), { path: "plugin" })?.note.chain;

beforeEach(() => {
    asked.length = 0;
    node = { ok: true, status: 200, id: ID };
    notesOf(undefined);
    for (const [name] of heldNotes()) dropHeld(name);
    setFold(undefined);
    vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
        // (Anything else is the legacy frame's question for the network's name as it loads: answered as the branding service answers it, test/held-name.ts.)
        if (!String(input).endsWith("/common/chainid")) return { ok: true, status: 200, arrayBuffer: async () => heldName.unset.answer().buffer };
        asked.push(init?.cache);
        return { ok: node.ok, status: node.status, json: async () => node.id };
    });
});

describe("the chain's id is asked of the node itself", () => {
    it("THE HOST'S QUESTION (host/chain-id.ts; the host frame's start and the sign-in pages' reading of who is entered): no-store, and the page's notes are told", async () => {
        expect(await askChainId()).toBe(ID);
        // FAULT (the request leaves the cache mode to the browser): red here, undefined.
        expect(asked).toEqual(["no-store"]);
        // FAULT (the notes are not told): red here, undefined.
        expect(noted()).toBe(ID);
    });
    it("no answer: said with the status, and the notes are told nothing", async () => {
        node = { ok: false, status: 503, id: ID };
        await expect(askChainId()).rejects.toThrow(/chain id could not be read \(503\)/);
        // FAULT (the notes are told before the answer is looked at): red here.
        expect(noted()).toBeUndefined();
    });

    it("THE SIGN-IN PAGES' QUESTION (sign-in/passkey.ts `fetchChainId`): no-store, the 32 bytes, and the page's notes are told the id as the node wrote it", async () => {
        const id = await fetchChainId();
        expect([id.length, id[0], id[31]]).toEqual([32, 0x0a, 0xff]);
        // FAULT (a plain request, as it was): red here, undefined.
        expect(asked).toEqual(["no-store"]);
        // FAULT (the notes are not told, or told the bytes written another way): red here.
        expect(noted()).toBe(ID);
    });
    it("an answer that is not 32 bytes is no chain id: refused, and the notes are told nothing", async () => {
        node = { ok: true, status: 200, id: "0A1B" };
        await expect(fetchChainId()).rejects.toThrow("Unexpected network id.");
        // FAULT (the notes are told before the answer is measured): red here.
        expect(noted()).toBeUndefined();
    });

    it("THE FOLD'S OWN QUESTION (host/signed-rows.ts, where a page folds with nobody's chain given): no-store, and the page's notes are told", async () => {
        // (The module loaded by an address of its own: it asks once for a page.)
        const rows = (await import(/* @vite-ignore */ `./host/signed-rows?load=${++loads}`)) as typeof import("./host/signed-rows");
        expect(noted()).toBeUndefined();
        await rows.foldNoted();
        // FAULT (a request that leaves the cache mode to the browser, as it was): red here, undefined.
        expect(asked).toEqual(["no-store"]);
        // FAULT (the notes are not told): red here, undefined.
        expect(noted()).toBe(ID);
    });

    it("THE LEGACY FRAME'S QUESTION (utils.ts, as the module loads): no-store, and the frame's notes are told", async () => {
        window.location.href = "https://supervisor.psibase.localhost/";
        const frame = (await import(/* @vite-ignore */ `./utils?load=${++loads}`)) as typeof import("./utils");
        expect(await frame.chainIdPromise).toBe(ID);
        // FAULT (`getJson` given no cache mode, as it was): red here, undefined.
        expect(asked).toEqual(["no-store"]);
        // FAULT (the notes are not told): red here, undefined.
        expect(noted()).toBe(ID);
    });
});
