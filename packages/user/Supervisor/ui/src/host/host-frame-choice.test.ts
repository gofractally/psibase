// WHICH FRAME a page of common-lib's `clientPlugin()` ends up with: the
// host-only frame (`/host.html` of the supervisor's origin) when it says it
// is ready in the protocol the page speaks, and otherwise the legacy
// supervisor's frame, with the host-only frame's element REMOVED.
//
// What `client-plugin.ts` (`hostOnlyFrame`) distinguishes, and all of it:
//   - READY in the page's protocol            -> kept;
//   - READY in another protocol               -> removed at once;
//   - the element's `error` event             -> removed at once;
//   - the element's `load`, then 2 s silence  -> removed;
//   - nothing at all for 15 s                 -> removed.
// A supervisor that has NO `/host.html` is the fourth: the node's "not
// found" answer is a document, an iframe fires `load` for it (not `error`)
// and it says nothing. So "the address is not there" and "a document that
// loaded and is silent" are ONE branch in the page, and this pins it
// (e2e/client-host.mjs holds the same branch to a browser with a frame
// that loads and says nothing; it no longer answers `/host.html` with a
// 404 itself, since it routes no request).
import { afterEach, describe, expect, it, vi } from "vitest";

const HOST = "iframe-client-host";
const LEGACY = "iframe-supervisor";

/** A page that has just called `clientPlugin()`: its host-only frame's element (a stand-in, as in on-session.test.ts) and the frame's voice. */
const page = async () => {
    vi.resetModules();
    vi.useFakeTimers();
    const lib = await import("@psibase/common-lib");
    const posted: unknown[] = [];
    const frame = { postMessage: (message: unknown) => void posted.push(message) };
    const create = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation(((tag: string, options?: ElementCreationOptions) => {
        if (tag !== "iframe") return create(tag, options);
        const element = create("div");
        let src = "";
        Object.defineProperty(element, "src", { get: () => src, set: (v: string) => (src = v) });
        Object.defineProperty(element, "contentWindow", { get: () => frame });
        return element;
    }) as typeof document.createElement);
    lib.clientPlugin();
    const element = document.getElementById(HOST) as HTMLIFrameElement;
    const origin = new URL(element.src).origin;
    const say = (data: unknown, from: { origin?: string; source?: unknown } = {}) =>
        window.dispatchEvent(new MessageEvent("message", { data, origin: from.origin ?? origin, source: (from.source ?? frame) as Window }));
    /** Lets what was decided happen (the choice is a promise's turn away). */
    const settle = () => vi.advanceTimersByTimeAsync(0);
    return { lib, element, say, posted, settle, path: new URL(element.src).pathname };
};
const hostFrame = () => document.getElementById(HOST);
const legacyFrame = () => document.getElementById(LEGACY);

describe("the frame a page of clientPlugin() uses", () => {
    afterEach(() => {
        vi.useRealTimers();
        vi.restoreAllMocks();
        hostFrame()?.remove();
        legacyFrame()?.remove();
    });

    it("asks for /host.html of the supervisor's origin, and for nothing of the legacy supervisor", async () => {
        const p = await page();
        expect(p.path).toBe("/host.html");
        expect(p.element.src).toBe(new URL(p.lib.siblingUrl(undefined, "supervisor")).origin + "/host.html");
        expect(legacyFrame()).toBeNull();
    });

    it("READY in the page's protocol: the host-only frame is kept and the page opens its channel to it; the legacy frame is never made", async () => {
        const p = await page();
        p.say({ type: p.lib.CLIENT_HOST_READY, protocol: p.lib.CLIENT_HOST_PROTOCOL, answers: [] });
        await p.settle();
        expect(hostFrame()).toBe(p.element);
        expect(p.posted).toHaveLength(1);
        // Nothing later undoes it: not the load, not either timer.
        p.element.dispatchEvent(new Event("load"));
        await vi.advanceTimersByTimeAsync(20000);
        expect(hostFrame()).toBe(p.element);
        expect(legacyFrame()).toBeNull();
    });

    it("READY in another protocol: removed at once, and the legacy supervisor is asked for", async () => {
        const p = await page();
        p.say({ type: p.lib.CLIENT_HOST_READY, protocol: p.lib.CLIENT_HOST_PROTOCOL + 98, answers: [] });
        await p.settle();
        expect(hostFrame()).toBeNull();
        expect(legacyFrame()).not.toBeNull();
        expect(p.posted).toEqual([]);
    });

    it("NO /host.html THERE, which is a document that loaded and says nothing: kept for 2 s after its load, then removed and the legacy supervisor asked for", async () => {
        const p = await page();
        // What an iframe does with the node's "not found" answer: `load`, never `error`.
        p.element.dispatchEvent(new Event("load"));
        await vi.advanceTimersByTimeAsync(1999);
        expect(hostFrame()).toBe(p.element);
        expect(legacyFrame()).toBeNull();
        await vi.advanceTimersByTimeAsync(1);
        expect(hostFrame()).toBeNull();
        expect(legacyFrame()).not.toBeNull();
        expect(p.posted).toEqual([]);
    });

    it("a frame that says READY within those 2 s is kept (a slow script is not an absent one)", async () => {
        const p = await page();
        p.element.dispatchEvent(new Event("load"));
        await vi.advanceTimersByTimeAsync(1500);
        p.say({ type: p.lib.CLIENT_HOST_READY, protocol: p.lib.CLIENT_HOST_PROTOCOL, answers: [] });
        await vi.advanceTimersByTimeAsync(5000);
        expect(hostFrame()).toBe(p.element);
        expect(legacyFrame()).toBeNull();
    });

    it("the element's error: removed at once", async () => {
        const p = await page();
        p.element.dispatchEvent(new Event("error"));
        await p.settle();
        expect(hostFrame()).toBeNull();
        expect(legacyFrame()).not.toBeNull();
    });

    it("neither a load nor a word: removed after 15 s, not before", async () => {
        const p = await page();
        await vi.advanceTimersByTimeAsync(14999);
        expect(hostFrame()).toBe(p.element);
        await vi.advanceTimersByTimeAsync(1);
        expect(hostFrame()).toBeNull();
        expect(legacyFrame()).not.toBeNull();
    });

    it("READY from anything but that frame at that origin is not heard: another window, another origin", async () => {
        const p = await page();
        const ready = { type: p.lib.CLIENT_HOST_READY, protocol: p.lib.CLIENT_HOST_PROTOCOL, answers: [] };
        p.say(ready, { source: { postMessage: () => undefined } });
        p.say(ready, { origin: "https://evil.example" });
        await p.settle();
        expect(p.posted).toEqual([]);
        // Still waited for: it is neither taken nor given up.
        expect(hostFrame()).toBe(p.element);
        expect(legacyFrame()).toBeNull();
    });
});
