// `onAsk` of common-lib's `clientPlugin()`: an app's permission dialog page (`/ask.html`) says it is ready, is
// handed the question its app's plugin asked, and answers it once (Supervisor DOCK-APPS.md, section 12; the
// supervisor's side is ask.ts). An ordinary page of the app says nothing and is handed nothing.
import { afterEach, describe, expect, it, vi } from "vitest";

/** A page at `path` with the host-only frame ready (a stand-in frame, as in on-session.test.ts), and the frame's side of the channel. */
const page = async (path: string) => {
    vi.resetModules();
    window.history.replaceState(null, "", path);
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
    const say = (data: unknown, from: { origin?: string; source?: unknown } = {}) =>
        window.dispatchEvent(new MessageEvent("message", { data, origin: from.origin ?? origin, source: (from.source ?? frame) as unknown as Window }));
    say({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: [] });
    for (let i = 0; i < 20 && posted.length === 0; ++i) await new Promise((r) => setTimeout(r, 1));
    const channel = posted[0].channel as string;
    const turn = () => new Promise((r) => setTimeout(r, 1));
    const ask = (id: number, more: object = {}, from?: Parameters<typeof say>[1]) =>
        say(buildClientPluginMessage(channel, { kind: "ask", id, from: "chat", text: "Replace notes.txt?", ...more }), from);
    const actions = () => posted.slice(1).map(({ type: _type, channel: _channel, ...rest }) => rest);
    return { plugin, posted, channel, ask, actions, turn };
};

describe("onAsk", () => {
    afterEach(() => {
        document.getElementById("iframe-client-host")?.remove();
        window.history.replaceState(null, "", "/");
    });

    it("on /ask.html: says ready once, however many handlers; is given the question as the plugin gave it; answers with its id, once", async () => {
        const p = await page("/ask.html");
        const seen: { from: string; text: string; data?: Uint8Array; answer(a: "yes" | "no"): void }[] = [];
        p.plugin.onAsk((q) => seen.push(q));
        const stop = p.plugin.onAsk(() => undefined);
        await p.turn();
        expect(p.actions()).toEqual([{ action: "ask-ready" }]);
        p.ask(4, { data: Uint8Array.of(9, 8) });
        expect(seen).toHaveLength(1);
        expect({ from: seen[0].from, text: seen[0].text, data: seen[0].data }).toEqual({ from: "chat", text: "Replace notes.txt?", data: Uint8Array.of(9, 8) });
        // Only yes or no is an answer; the first one counts.
        seen[0].answer("maybe" as "yes");
        seen[0].answer("no");
        seen[0].answer("yes");
        expect(p.actions()).toEqual([{ action: "ask-ready" }, { action: "ask-answer", id: 4, answer: "no" }]);
        stop();
    });

    it("an ordinary page of the app says nothing, and a question that reaches it all the same is given to no handler", async () => {
        const p = await page("/index.html");
        const seen: unknown[] = [];
        const errors = vi.spyOn(console, "error").mockImplementation(() => undefined);
        p.plugin.onAsk((q) => seen.push(q));
        errors.mockRestore();
        await p.turn();
        expect(p.actions()).toEqual([]);
        p.ask(4);
        expect(seen).toEqual([]);
        expect(p.actions()).toEqual([]);
    });

    it("a dialog page that registered nothing has said nothing and takes no question; one that did takes it only from its supervisor's frame", async () => {
        const silent = await page("/ask.html");
        await silent.turn();
        silent.ask(4);
        expect(silent.actions()).toEqual([]);
        const p = await page("/ask.html");
        const seen: unknown[] = [];
        p.plugin.onAsk((q) => seen.push(q));
        await p.turn();
        p.ask(4, {}, { origin: "https://evil.example" });
        p.ask(4, {}, { source: { postMessage: () => undefined } });
        expect(seen).toEqual([]);
        p.ask(4);
        expect(seen).toHaveLength(1);
    });
});
