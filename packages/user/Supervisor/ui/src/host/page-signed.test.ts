// `signedLog` of common-lib's `clientPlugin()` (the page's side of reading the log of what was sent): what it asks
// the supervisor's frame, that ONLY a call that says so is marked as following the person's press, and that a call
// which the frame says is WAITING ON THE PERSON is waited for without end, where any other gives up.
import { afterEach, describe, expect, it, vi } from "vitest";

/** A page with the host-only frame ready (a stand-in that records what is posted to it), as page-live.test.ts. */
const page = async (answers: string[] = ["session", "network-name", "signed"]) => {
    vi.resetModules();
    const { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, buildClientPluginMessage, clientPlugin } = await import("@psibase/common-lib");
    document.getElementById("iframe-client-host")?.remove();
    const posted: any[] = [];
    const frame = { postMessage: (message: unknown) => void posted.push(message) };
    const create = document.createElement.bind(document);
    const spy = vi.spyOn(document, "createElement").mockImplementation(((tag: string, options?: ElementCreationOptions) => {
        if (tag !== "iframe") return create(tag, options);
        const element = create("div");
        let src = "";
        Object.defineProperty(element, "src", { get: () => src, set: (v: string) => (src = v) });
        Object.defineProperty(element, "contentWindow", { get: () => frame });
        return element;
    }) as typeof document.createElement);
    const plugin = clientPlugin();
    spy.mockRestore();
    const element = document.getElementById("iframe-client-host") as HTMLIFrameElement;
    const origin = new URL(element.src).origin;
    const say = (data: unknown) => window.dispatchEvent(new MessageEvent("message", { data, origin, source: frame as unknown as Window }));
    say({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers });
    for (let i = 0; i < 20 && posted.length === 0; ++i) await new Promise((r) => setTimeout(r, 1));
    const channel = posted[0].channel as string;
    const back = (payload: object) => say(buildClientPluginMessage(channel, payload as never));
    const of = (action: string) => posted.filter((m) => m.action === action);
    return { plugin, of, back };
};
const turns = () => new Promise((r) => setTimeout(r, 5));
/** What a promise came to, so far. */
const watch = <T>(promise: Promise<T>) => {
    const said: { value?: T; error?: { code?: string; message?: string } } = {};
    promise.then(
        (value) => void (said.value = value),
        (error) => void (said.error = error),
    );
    return said;
};
const ROW = { name: "aa00000001", at: 1, path: "plugin", account: "alice", to: "", id: "ab".repeat(32), actions: [], actionCount: 0, claims: 0, proofs: 0, size: 3, state: "sent", differs: false };

describe("clientPlugin().signedLog", () => {
    afterEach(() => {
        vi.useRealTimers();
        document.getElementById("iframe-client-host")?.remove();
    });

    it("asks the frame for the account's rows, and names no app; only a call that says so is marked as following a press", async () => {
        const p = await page();
        void p.plugin.signedLog("alice").catch(() => undefined);
        void p.plugin.signedLog("alice", { limit: 5, before: 99 }).catch(() => undefined);
        void p.plugin.signedLog("alice", { ask: true }).catch(() => undefined);
        void p.plugin.signedLog("alice", { ask: false, onAsking: () => undefined }).catch(() => undefined);
        void p.plugin.signedLog("alice", { at: 7, name: "aa00000007" }).catch(() => undefined);
        await turns();
        const asked = p.of("signed").map(({ type: _t, channel: _c, id: _i, ...rest }) => rest);
        expect(asked).toEqual([
            { action: "signed", as: "alice" },
            { action: "signed", as: "alice", before: 99, limit: 5 },
            { action: "signed", as: "alice", ask: true },
            { action: "signed", as: "alice" },
            { action: "signed", as: "alice", at: 7, name: "aa00000007" },
        ]);
    });
    it("is answered with the rows, or rejects with the frame's code", async () => {
        const p = await page();
        const a = watch(p.plugin.signedLog("alice"));
        const b = watch(p.plugin.signedLog("alice"));
        await turns();
        const [first, second] = p.of("signed").map((m) => m.id as number);
        p.back({ kind: "signed", id: first, ok: true, rows: [ROW], more: true });
        p.back({ kind: "signed", id: second, ok: false, code: "no-leave", message: "not given" });
        await turns();
        expect(a.value).toEqual({ rows: [ROW], more: true });
        expect(b.error).toMatchObject({ code: "no-leave", message: "not given" });
    });
    it("a frame that never said it reads the log is not asked", async () => {
        const p = await page(["session", "network-name"]);
        const a = watch(p.plugin.signedLog("alice"));
        await turns();
        expect(p.of("signed")).toEqual([]);
        expect(a.error).toMatchObject({ code: "unavailable", message: "this supervisor has no call that reads the log of what was sent" });
    });
    it("a frame that does not answer is given up on after twenty seconds", async () => {
        const p = await page();
        vi.useFakeTimers();
        const a = watch(p.plugin.signedLog("alice"));
        await vi.advanceTimersByTimeAsync(19_000);
        expect(a.error).toBeUndefined();
        await vi.advanceTimersByTimeAsync(1_500);
        expect(a.error).toMatchObject({ code: "unavailable", message: "the supervisor did not answer" });
    });
    it("A CALL THE FRAME SAYS IS WAITING ON THE PERSON is waited for however long they take, and the page is told it waits", async () => {
        const p = await page();
        vi.useFakeTimers();
        let waits = 0;
        const a = watch(p.plugin.signedLog("alice", { onAsking: () => void ++waits }));
        await vi.advanceTimersByTimeAsync(10);
        const id = p.of("signed")[0].id as number;
        p.back({ kind: "signed", id, asking: true });
        expect(waits).toBe(1);
        // Ten minutes: no answer, and no giving up.
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([a.value, a.error]).toEqual([undefined, undefined]);
        p.back({ kind: "signed", id, ok: true, rows: [], more: false });
        await vi.advanceTimersByTimeAsync(10);
        expect(a.value).toEqual({ rows: [], more: false });
        // (And a page's own function that throws is not the call's fault.)
        const b = watch(
            p.plugin.signedLog("alice", {
                onAsking: () => {
                    throw new Error("the page's own");
                },
            }),
        );
        await vi.advanceTimersByTimeAsync(10);
        const next = p.of("signed")[1].id as number;
        p.back({ kind: "signed", id: next, asking: true });
        p.back({ kind: "signed", id: next, ok: false, code: "no-leave", message: "not now" });
        await vi.advanceTimersByTimeAsync(10);
        expect(b.error).toMatchObject({ code: "no-leave" });
    });
});
