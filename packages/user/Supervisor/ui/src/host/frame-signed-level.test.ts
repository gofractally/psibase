// THE DOCK'S WORD ON HOW ITS WINDOW RUNS, AT THE SUPERVISOR'S FRAME (frame.ts `handle`; signed-dock.ts `dockLevel`):
// said by the dock's top page on its own channel, with no id and no answer, and it is what a page that asks for the
// space is told of the storage. (What "everything is kept" comes to in the store: signed-space.test.ts.)
import { CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";
import { dockLevel, isDockLevel } from "./signed-dock";
import { TAB_CEILING, TAB_QUOTA } from "./signed-rows";

vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        attach(_channel: Channel) {}
        detach() {}
        notBelow() {}
        end() {}
    },
}));
// WHO IS SIGNED IN is the key store's record: here the dock, and every app, is entered as alice.
vi.mock("./session-reader", async (original) => ({
    ...(await original<typeof import("./session-reader")>()),
    readSession: async () => ({ ok: true, session: { user: "alice", accounts: ["alice"] }, names: undefined }),
}));

const NETWORK = "net.example:8443";
const DOCK = `https://home.${NETWORK}`;
const APP = `https://activity.${NETWORK}`;
const CHAIN = "c0ffee";
const PAGE = "activity:1:main";

/** What the frame posted to the dock's top window (this frame's parent and top: here, the test's own window). */
const toDock: { message: any; to: string }[] = [];
const kinds = (channel: string) => toDock.filter((g) => g.message.channel === channel && g.message.payload).map((g) => g.message.payload);
/**
 * Waits for `there`, looked at when the frame posts and at each turn of the test's own; a thing that never comes is
 * an error, never a wait that ran out and went on.
 */
const until = async (there: () => boolean, what: string) => {
    const end = Date.now() + 4000;
    while (!there()) {
        if (Date.now() > end) throw new Error(`never came: ${what}`);
        await new Promise((turn) => setTimeout(turn, 1));
    }
};
let handle: (event: MessageEvent) => void;
/** A message as the frame's entry hands it on: from the window `source`, at `origin`. */
const say = (origin: string, source: unknown, channel: string, more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, ...more }, origin, source } as unknown as MessageEvent);
/** The dock's top page says how it runs. */
const level = (word: unknown) => say(DOCK, window, "dock", { action: "level", level: word });
let asked = 1000;
/** What a page with leave is told of the storage, asked now: after every word that was said before. */
const told = async () => {
    const id = ++asked;
    say(DOCK, window, PAGE, { action: "signed", id, as: "alice", space: true });
    const answer = () => kinds(PAGE).find((p) => p.kind === "signed" && p.id === id);
    await until(() => !!answer(), `the answer to the page's request ${id} for the space`);
    const { kept, ceiling, quota } = answer().space;
    return { kept, ceiling, quota };
};
const UNSAID = { kept: undefined, ceiling: TAB_CEILING, quota: TAB_QUOTA };
const TAB = { kept: false, ceiling: TAB_CEILING, quota: TAB_QUOTA };
const KEPT = { kept: true, ceiling: 0, quota: 0 };

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    vi.spyOn(window, "postMessage").mockImplementation(((message: unknown, to: string) => void toDock.push({ message, to })) as never);
    const { createClientPluginHost } = await import("./frame");
    handle = createClientPluginHost({ identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve(CHAIN)).handle;
    // The dock carries a page of Activity, that page is entered and on its host, and the app has leave to read.
    say(DOCK, window, PAGE, { action: "open", view: "activity" });
    say(DOCK, window, PAGE, { action: "session", id: 900 });
    await until(() => kinds(PAGE).some((p) => p.kind === "session" && p.user === "alice"), "the page's session");
    // (On its host: only then is the page answered for. Asked until it is, each asking when the one before was answered.)
    const end = Date.now() + 4000;
    for (let id = 901; ; ++id) {
        if (Date.now() > end) throw new Error("the page never came on its host");
        say(DOCK, window, PAGE, { action: "signed", id, as: "nobody" });
        const answer = () => kinds(PAGE).find((p) => p.kind === "signed" && p.id === id);
        await until(() => !!answer(), `the answer to the page's request ${id}`);
        if (answer().code === "another-account" && /not signed in as that account/.test(answer().message)) break;
    }
    await (await import("./signed-rows")).browserSigned().setReader(CHAIN, "alice", "activity", true);
});
beforeEach(() => void (toDock.length = 0));

describe("the dock's word on how its window runs", () => {
    it("is a message of its own, on `dock`: not a request of the page library's (the frame's entry lets it in by its own shape); which word it is, is not part of that shape", () => {
        const m = { type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "level", level: "installed" };
        expect([isDockLevel(m), isClientPluginRequest(m)]).toEqual([true, false]);
        expect(isDockLevel({ ...m, level: 7 })).toBe(true);
        for (const not of [{ ...m, channel: "dock/activity" }, { ...m, channel: PAGE }, { ...m, type: "CLIENT_PLUGIN_MESSAGE" }, { ...m, action: "levels" }, null]) expect(isDockLevel(not), JSON.stringify(not)).toBe(false);
    });
    it('UNTIL IT IS SAID nothing is said of the storage; "installed", "light" and "full" say everything is kept; "web" says it is not', async () => {
        expect(await told()).toEqual(UNSAID);
        for (const word of ["installed", "light", "full"]) {
            level(word);
            expect(await told(), word).toEqual(KEPT);
            level("web");
            expect(await told(), `web, after ${word}`).toEqual(TAB);
        }
        // (No id, and no answer: nothing went to the dock on its own channel for any of them.)
        expect(toDock.filter((g) => g.message.channel === "dock")).toEqual([]);
    });
    it.each([["Installed"], [""], [3], [undefined], [["full"]]])("A WORD THAT IS NONE OF THE FOUR (%j) leaves it untold: what was told before it is told no longer", async (word) => {
        level("installed");
        expect(await told()).toEqual(KEPT);
        level(word);
        expect(await told()).toEqual(UNSAID);
    });
    it("ONLY THE DOCK'S TOP PAGE IS BELIEVED: not a page of an app, not a window at the dock's origin that is not this frame's parent, and not on any channel but `dock`", async () => {
        const other = { postMessage: () => undefined };
        level(undefined);
        say(APP, window, "dock", { action: "level", level: "full" });
        say(DOCK, other, "dock", { action: "level", level: "full" });
        say(DOCK, window, PAGE, { action: "level", level: "full" });
        say(DOCK, window, "dock/activity", { action: "level", level: "full" });
        expect(await told()).toEqual(UNSAID);
        // (The same word, from the dock's top page.)
        level("full");
        expect(await told()).toEqual(KEPT);
        // (And what the dock said is not taken back by another's word.)
        say(APP, window, "dock", { action: "level", level: "web" });
        say(DOCK, other, "dock", { action: "level", level: "web" });
        expect(await told()).toEqual(KEPT);
    });
    it("and the dock's page is the top one: a word from this frame's parent is not taken where that parent is inside another window", () => {
        const parent = {};
        const heard: unknown[] = [];
        const event = { data: { type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "level", level: "full" } as const, origin: DOCK, source: parent };
        const frame = (top: unknown) => ({ mine: `https://supervisor.${NETWORK}`, frame: { parent, top } });
        dockLevel(frame({}), event, (word) => void heard.push(word));
        expect(heard).toEqual([]);
        dockLevel(frame(parent), event, (word) => void heard.push(word));
        expect(heard).toEqual(["full"]);
    });
});
