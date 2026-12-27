// @vitest-environment node
// "ERASE WHAT THIS BROWSER KEPT", AT THE DOCK'S WORD (erase-dock.ts; gofractally/psibase#3342): what the word is, who
// it is taken from, that it erases once and answers what it did, and what the frame's hello names. (The erasing
// itself: storage-kept.test.ts. The word as it reaches the frame, and this document's own storage: frame-erase.test.ts.)
import { describe, expect, it } from "vitest";

import { CLIENT_HOST_ANSWERS, CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";

import { isDockBackgroundRequest } from "./background-dock";
import { type DockEraseAnswer, type DockEraseDeps, dockEraseMessage, dockErasing, helloAnswers, isDockEraseRequest } from "./erase-dock";
import { isDockOutsideRequest } from "./outside-dock";
import { isDockSignedRequest } from "./signed-dock";
import type { ErasedPart } from "./storage-keys";

const MINE = "https://supervisor.net.example";
const DOCK = "https://home.net.example";

/** A frame of the supervisor whose parent is the top window (the dock's page, when the origin says so), and an erasing that counts its runs. */
const made = (over: Partial<DockEraseDeps> = {}, left: ErasedPart[] = []) => {
    const top = { name: "top" };
    let runs = 0;
    const deps: DockEraseDeps = {
        mine: MINE,
        frame: { parent: top, top },
        erase: async () => {
            ++runs;
            return left;
        },
        ...over,
    };
    const dock = dockErasing(deps);
    let last = 0;
    const send = (from: { origin?: string; source?: unknown; channel?: string } = {}): Promise<DockEraseAnswer> =>
        dock.answer({
            origin: from.origin ?? DOCK,
            source: "source" in from ? from.source : top,
            data: { type: CLIENT_PLUGIN_REQUEST, channel: from.channel ?? "dock", action: "erase-kept", id: ++last },
        });
    return { top, send, runs: () => runs, last: () => last };
};

describe("the dock's word for the erasing: the message", () => {
    const WORD = { type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "erase-kept", id: 1 };
    it("is `erase-kept` with a numbered id", () => {
        expect(isDockEraseRequest(WORD)).toBe(true);
    });
    it("is nothing the page library's requests or the dock's other actions are", () => {
        expect(isClientPluginRequest(WORD) || isDockOutsideRequest(WORD) || isDockBackgroundRequest(WORD) || isDockSignedRequest(WORD)).toBe(false);
    });
    it.each([
        ["without an id", { type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "erase-kept" }],
        ["with another action", { type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "erase", id: 1 }],
        ["of another type", { type: "other", channel: "dock", action: "erase-kept", id: 1 }],
        ["with a channel that is no name", { type: CLIENT_PLUGIN_REQUEST, channel: 7, action: "erase-kept", id: 1 }],
        ["that is nothing", null],
    ])("a message %s is not the word", (_what, message) => {
        expect(isDockEraseRequest(message)).toBe(false);
    });
    it("is answered in the envelope the dock's other actions are answered in", () => {
        expect(dockEraseMessage("dock", { id: 7, ok: false, why: "not-erased", left: ["rows"] })).toEqual({
            type: CLIENT_PLUGIN_MESSAGE,
            channel: "dock",
            action: "reply",
            id: 7,
            ok: false,
            why: "not-erased",
            left: ["rows"],
            payload: { kind: "reply", id: 7, ok: false, why: "not-erased", left: ["rows"] },
        });
    });
});

describe("the frame's hello names the word, beside what a page may ask", () => {
    it("everything the page library's list names, then `erase-kept`", () => {
        expect(helloAnswers()).toEqual([...CLIENT_HOST_ANSWERS, "erase-kept"]);
    });
});

describe("ONLY THE DOCK'S TOP PAGE has what this browser kept erased, on its own channel", () => {
    it("the dock's top page, on `dock`: erased once, and answered that all of it is gone", async () => {
        const h = made();
        expect(await h.send()).toEqual({ id: 1, ok: true });
        expect(h.runs()).toBe(1);
    });

    it.each([
        ["an app's page (it may name its channel `dock`)", { origin: "https://ex.net.example" }],
        ["an origin that only starts as the dock's", { origin: "https://homes.net.example" }],
        ["the dock's name in another scheme", { origin: "http://home.net.example" }],
        ["the dock's name at another port", { origin: "https://home.net.example:8443" }],
        ["this origin's own page (the sign-in page, in a slot of the dock or in a tab)", { origin: MINE }],
        ["the dock's origin in a window that is not this frame's parent (an app's slot, another tab)", { source: { name: "a frame under the top" } }],
        ["a window nobody names", { source: null }],
    ])("%s: nothing is erased, and it is told so", async (_who, from) => {
        const h = made();
        expect(await h.send(from)).toEqual({ id: 1, ok: false, why: "not-the-dock" });
        expect(h.runs()).toBe(0);
    });

    it("a frame whose parent is not the top window (this page framed by an app's page in a slot of the dock; the dock's page in somebody's frame): nothing is erased", async () => {
        const parent = { name: "a page that frames this one, itself in a frame" };
        const h = made({ frame: { parent, top: { name: "top" } } });
        expect(await h.send({ source: parent })).toEqual({ id: 1, ok: false, why: "not-the-dock" });
        expect(h.runs()).toBe(0);
    });

    it.each(["ex:1:main", "dock/ex", "Dock", ""])("on the channel %j, which is not the dock's own: nothing is erased", async (channel) => {
        const h = made();
        expect(await h.send({ channel })).toEqual({ id: 1, ok: false, why: "not-the-dock" });
        expect(h.runs()).toBe(0);
    });
});

describe("the answer says what was done", () => {
    it("a part that could not be emptied: a failure, with the parts that were left", async () => {
        const h = made({}, ["rows", "signed"]);
        expect(await h.send()).toEqual({ id: 1, ok: false, why: "not-erased", left: ["rows", "signed"] });
    });
    it("an erasing that ended with no word of what it did: a failure that names every part", async () => {
        const h = made({ erase: () => Promise.reject(new Error("no")) });
        expect(await h.send()).toEqual({ id: 1, ok: false, why: "not-erased", left: ["rows", "outside", "signed"] });
    });
    it("ONE ERASING AT A TIME: a word that comes while one runs starts no second, and each is answered with its own id when that one ends", async () => {
        let end: (left: ErasedPart[]) => void = () => undefined;
        let runs = 0;
        const h = made({ erase: () => new Promise<ErasedPart[]>((resolve) => (++runs, (end = resolve))) });
        const first = h.send();
        const second = h.send();
        // (Both are in: one erasing runs.)
        await Promise.resolve();
        expect(runs).toBe(1);
        end([]);
        expect([await first, await second]).toEqual([
            { id: 1, ok: true },
            { id: 2, ok: true },
        ]);
    });
    it("a word after one has ended erases again", async () => {
        const h = made();
        await h.send();
        await h.send();
        expect(h.runs()).toBe(2);
    });
});
