// @vitest-environment node
// WHAT THE VAULT'S FRAME IN THE ENTERING PAGE POSTS (enter/frame.ts): its answer goes to the window directly above
// it, an app's page of ANOTHER ORIGIN, and what goes is the walked message (keystore-wire.ts `forPost`).
//
// enter/frame.ts is a page's own script: loading it takes up the window's messages. Here it is loaded with stand-ins
// for what a browser gives a frame (its window and the one above, where it is) and for what `enter/begin` asks of the
// vault's store and of the node; a message is handed to the listener it registered, as a browser hands one. THE
// REQUEST AN ANSWER CARRIES is what `newRequest` hands back, and a test says what that is: text, as it always is, or
// an array cut out of a larger buffer, which no caller hands today and which the post must not let across whole.
import { afterEach, describe, expect, it, vi } from "vitest";

const NOTES = "https://notes.net.test";

/** Everything `postMessage` of the window above was handed, each time. */
let posted: unknown[][];
let parent: { postMessage: (...handed: unknown[]) => void };
let listener: (event: { origin: string; source: unknown; data: unknown }) => void;

/** The frame's page, loaded under the page of the app `notes`; `request`: what `newRequest` hands back. */
const load = async (request: unknown) => {
    posted = [];
    parent = { postMessage: (...handed: unknown[]) => void posted.push(handed) };
    const window: Record<string, unknown> = {
        addEventListener: (kind: string, fn: typeof listener) => {
            if (kind === "message") listener = fn;
        },
    };
    window.parent = parent;
    window.top = parent;
    vi.stubGlobal("window", window);
    vi.stubGlobal("location", { protocol: "https:", host: "vault.net.test", ancestorOrigins: [NOTES] });
    vi.stubGlobal("indexedDB", {});
    vi.resetModules();
    // (The vault's own storage is seen here: nothing kept for the app is looked up.)
    vi.doMock("../store", () => ({ seesOwnPage: async () => true, idsWith: async () => [] }));
    vi.doMock("../transit", () => ({ isAppName: (name: unknown) => name === "notes", keysFor: async () => undefined, leaveOtk: async () => undefined, take: async () => undefined }));
    vi.doMock("./request", () => ({ newRequest: async () => request, pendingRequest: async () => undefined, dropPending: async () => undefined }));
    await import("./frame");
};
/** The page above asks the frame to make ready, and the frame's answer to it. */
const begun = async (): Promise<unknown[]> => {
    listener({ origin: NOTES, source: parent, data: { v: 1, id: "q1", type: "enter/begin" } });
    await vi.waitFor(() => expect(posted.length).toBe(1));
    return posted[0];
};

afterEach(() => {
    vi.doUnmock("../store");
    vi.doUnmock("../transit");
    vi.doUnmock("./request");
    vi.unstubAllGlobals();
});

describe("the entering frame's answer to the page above it", () => {
    it("goes to the window directly above, at the origin of the app's page that asked, and nothing comes with it", async () => {
        await load("the-request");
        expect(await begun()).toEqual([{ v: 1, id: "q1", type: "enter/begun", request: "the-request" }, NOTES]);
    });

    it("AN ARRAY IN AN ANSWER, CUT OUT OF A LARGER BUFFER, LEAVES AS AN ARRAY OF EXACTLY ITS OWN SIZE: nothing that lay beside it crosses", async () => {
        const whole = new Uint8Array(28).fill(0xee);
        whole.set([1, 2, 3, 4], 16);
        await load(whole.subarray(16, 20));
        const [message, origin] = (await begun()) as [{ type: string; request: Uint8Array }, string];
        expect([message.type, origin]).toEqual(["enter/begun", NOTES]);
        expect(Array.from(new Uint8Array(message.request.buffer))).toEqual([1, 2, 3, 4]);
    });
});
