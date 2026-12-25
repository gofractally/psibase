// `call` of common-lib's `clientPlugin()` (the page's side) WHEN ANOTHER APP'S QUESTION TO THE PERSON ENDED WITH NOTHING
// DECIDED, in the dock (../../../DOCK-APPS.md, section 5): the supervisor's reply carries HOW in one word beside the
// failure (`undecided`), the call rejects with a `ClientPluginError` that carries it, and the page reads it with
// `undecidedHow`. The word and nothing else. On a page of its own nothing changes: `needsUser` and its hop.
import { afterEach, describe, expect, it, vi } from "vitest";

const page = async () => {
    vi.resetModules();
    const { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, buildClientPluginMessage, clientPlugin, needsUser, undecidedHow } = await import("@psibase/common-lib");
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
    say({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: ["session", "network-name", "live"] });
    for (let i = 0; i < 20 && posted.length === 0; ++i) await new Promise((r) => setTimeout(r, 1));
    const channel = posted[0].channel as string;
    const back = (payload: object) => say(buildClientPluginMessage(channel, payload as never));
    /** A call of the page's, answered by the supervisor with `reply` (a failure): what the page caught. */
    const failed = async (reply: object) => {
        const caught = (plugin.call("withdraw" as never) as Promise<unknown>).then(
            () => {
                throw new Error("the call did not fail");
            },
            (e: unknown) => e,
        );
        await new Promise((r) => setTimeout(r, 5));
        const id = posted.filter((m) => m.action === "call").at(-1).id as number;
        back({ kind: "reply", id, ok: false, source: "plugin", message: REFUSAL, ...reply });
        return (await caught) as Error & { source?: string; needs?: unknown; undecided?: unknown };
    };
    return { failed, needsUser, undecidedHow };
};
const ID = "0123456789abcdef0123456789abcdef";
const REFUSAL = `needs-user: tokens ${ID}: Wallet needs your OK: @ex wants to move 2 psi.`;

describe("clientPlugin().call, when the dock's question ended with nothing decided", () => {
    afterEach(() => document.getElementById("iframe-client-host")?.remove());

    it("the failure the page catches carries how, in the supervisor's word, and the reader says it; it is no hop", async () => {
        const p = await page();
        for (const how of ["closed", "busy", "blocked", "cannot-show"] as const) {
            const e = await p.failed({ undecided: how });
            expect(e.name).toBe("ClientPluginError");
            expect(e.source).toBe("plugin");
            expect(e.undecided).toBe(how);
            expect(p.undecidedHow(e)).toBe(how);
            expect(p.needsUser(e)).toBeNull();
            // (The text is the plugin's, as before: the page has it, and does not show it.)
            expect(e.message).toBe(REFUSAL);
        }
    });

    it("what is not one of the four words is not handed to the page: more than the word, or another word", async () => {
        const p = await page();
        for (const undecided of [{ how: "closed", app: "tokens", request: ID }, "declined", `closed ${ID}`, 1]) {
            const e = await p.failed({ undecided });
            expect(e.undecided, JSON.stringify(undecided)).toBeUndefined();
            expect(p.undecidedHow(e)).toBeNull();
        }
    });

    it("a failure with no word is as before: none is read out of its text; and on a page of its own the hop is offered as before", async () => {
        const p = await page();
        const plain = await p.failed({});
        expect(plain.undecided).toBeUndefined();
        expect(p.undecidedHow(plain)).toBeNull();
        const hop = await p.failed({ needsUser: { app: "tokens", hop: "ab".repeat(16) } });
        expect(p.undecidedHow(hop)).toBeNull();
        expect(p.needsUser(hop)).toEqual({ app: "tokens", hop: "ab".repeat(16), sentence: "Wallet needs your OK: @ex wants to move 2 psi." });
    });
});
