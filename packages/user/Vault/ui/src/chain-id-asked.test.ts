// THE CHAIN'S ID IS ASKED OF THE NODE ITSELF, by the vault's two askers (session.ts `chainId` says why): the pages'
// and the signing frame's (session.ts), and the frames' in an app's entering page (enter/believed.ts `chainHex`,
// which enter/frame.ts asks by too). Each request says `no-store`, so that no answer the browser kept from before is
// handed over in the node's place.
//
// What is played is the browser's `fetch` itself: what each request for the id said of the browser's cache.
import { beforeEach, describe, expect, it, vi } from "vitest";

import { chainHex } from "./enter/believed";

/** The id as a node writes it: 32 bytes, in capitals. */
const ID = "0A1B2C3D4E5F60718293A4B5C6D7E8F900112233445566778899AABBCCDDEEFF";

/** Each request for the chain's id, in order: what it said of the browser's cache. */
const asked: (RequestCache | undefined)[] = [];
/** Whether the node answers the question. */
let answers = true;
/** A module is loaded by an address of its own where it keeps the answer for the document's life. */
let loads = 0;

beforeEach(() => {
    asked.length = 0;
    answers = true;
    vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
        if (url !== "/common/chainid") return new Response("", { status: 404 });
        asked.push(init?.cache);
        return answers ? new Response(JSON.stringify(ID)) : new Response("", { status: 503 });
    });
});

describe("the chain's id is asked of the node itself", () => {
    it("THE PAGES' AND THE SIGNING FRAME'S QUESTION (session.ts `chainId`): no-store, and the 32 bytes", async () => {
        const session = (await import(/* @vite-ignore */ `./session?load=${++loads}`)) as typeof import("./session");
        const id = await session.chainId();
        expect([id.length, id[0], id[31]]).toEqual([32, 0x0a, 0xff]);
        // FAULT (a plain request, as it was): red here, undefined.
        expect(asked).toEqual(["no-store"]);
    });
    it("a question that failed is asked again, of the node again", async () => {
        const session = (await import(/* @vite-ignore */ `./session?load=${++loads}`)) as typeof import("./session");
        answers = false;
        await expect(session.chainId()).rejects.toThrow("The network could not be asked which it is.");
        answers = true;
        expect((await session.chainId()).length).toBe(32);
        expect(asked).toEqual(["no-store", "no-store"]);
    });
    it("THE ENTERING FRAMES' QUESTION (enter/believed.ts `chainHex`): no-store, and the id in small letters; nothing where the node does not answer", async () => {
        expect(await chainHex()).toBe(ID.toLowerCase());
        // FAULT (a plain request, as it was): red here, undefined.
        expect(asked).toEqual(["no-store"]);
        answers = false;
        expect(await chainHex()).toBeUndefined();
        expect(asked).toEqual(["no-store", "no-store"]);
    });
});
