// `onSession` of common-lib's `clientPlugin()`: it is told at every change
// of the session a page was talking to, and at every change of the USER the
// page was told of, also one that comes while the page's session number is
// still 0 (the frame tells a change of user as `starting`, the new user,
// session 0: frame.ts `changed`).
import type { ClientPluginState } from "@psibase/common-lib";
import { afterEach, describe, expect, it, vi } from "vitest";

/**
 * A page with the host-only frame ready, and the frame's side of the channel.
 * (The frame is a stand-in: the test's DOM loads no page into an iframe. It
 * is an element with the id and address the page gives it and a window
 * that records what is posted to it.)
 */
const page = async () => {
    // A page has ONE `clientPlugin()`: each test is a page of its own.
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
    say({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: ["session", "network-name"] });
    // The page opens its channel: its first message says which.
    for (let i = 0; i < 20 && posted.length === 0; ++i) await new Promise((r) => setTimeout(r, 1));
    const channel = posted[0].channel as string;
    const sessions: ClientPluginState[] = [];
    const states: ClientPluginState[] = [];
    plugin.onSession((s) => sessions.push(s));
    plugin.onState((s) => states.push(s));
    const state = (status: ClientPluginState["status"], user: string, session: number) =>
        say(buildClientPluginMessage(channel, { kind: "state", state: { status, reason: "", user, service: "tokens2", session } }));
    return { plugin, state, sessions, states, posted, frame };
};

describe("onSession", () => {
    afterEach(() => document.getElementById("iframe-client-host")?.remove());

    it("is not told at the first state, nor when the first session gets its number", async () => {
        const p = await page();
        p.state("starting", "alice", 0);
        p.state("live", "alice", 5);
        p.state("live", "alice", 5);
        expect(p.sessions).toEqual([]);
        expect(p.plugin.state().user).toBe("alice");
    });

    it("is told once when the user changes after a session was numbered (`starting` as the new user, then its host's state)", async () => {
        const p = await page();
        p.state("starting", "alice", 0);
        p.state("live", "alice", 5);
        p.state("starting", "bob", 0);
        expect(p.sessions.map((s) => [s.user, s.session])).toEqual([["bob", 0]]);
        p.state("live", "bob", 7);
        expect(p.sessions).toHaveLength(1);
    });

    it("is told when the user changes WHILE THE SESSION NUMBER IS STILL 0: attached as one user, another before the first numbered state", async () => {
        const p = await page();
        p.state("starting", "alice", 0);
        p.state("starting", "bob", 0);
        expect(p.sessions.map((s) => [s.user, s.session])).toEqual([["bob", 0]]);
        // The new host's first numbered state is not one more change.
        p.state("live", "bob", 7);
        expect(p.sessions).toHaveLength(1);
        // And once more, to nobody, still before any number.
        const q = await page();
        q.state("starting", "alice", 0);
        q.state("starting", "", 0);
        q.state("starting", "carol", 0);
        expect(q.sessions.map((s) => s.user)).toEqual(["", "carol"]);
    });

    it("a call that was open when the user changed at session 0 rejects `session-ended`: it was asked as another user", async () => {
        const p = await page();
        p.state("starting", "alice", 0);
        const asked = p.plugin.attempt("balances", {});
        // (The call is on its way to the frame.)
        for (let i = 0; i < 50 && !p.posted.some((m) => m.action === "call"); ++i) await new Promise((r) => setTimeout(r, 1));
        expect(p.posted.some((m) => m.action === "call")).toBe(true);
        p.state("starting", "bob", 0);
        const answer = await asked;
        expect(answer.ok).toBe(false);
        expect(!answer.ok && answer.error.code).toBe("session-ended");
    });

    it("is told when the same user's session is another (the plugin was started again)", async () => {
        const p = await page();
        p.state("live", "alice", 5);
        p.state("live", "alice", 6);
        expect(p.sessions.map((s) => s.session)).toEqual([6]);
    });
});

// `callAs`: the page names the account it shows, with the call (the frame's
// part: call-as.ts).
describe("callAs", () => {
    afterEach(() => document.getElementById("iframe-client-host")?.remove());
    const sent = async (p: Awaited<ReturnType<typeof page>>, n: number) => {
        for (let i = 0; i < 50 && p.posted.filter((m) => m.action === "call").length < n; ++i) await new Promise((r) => setTimeout(r, 1));
        return p.posted.filter((m) => m.action === "call");
    };

    it("sends the name given when it was called, whatever the page is told afterwards; `call` sends none", async () => {
        const p = await page();
        p.state("live", "alice", 5);
        void p.plugin.callAs("alice", "credit", { to: "carol" }).catch(() => undefined);
        // The frame says the page's app is somebody else's by now: the call that was made still names alice.
        p.state("starting", "bob", 0);
        void p.plugin.callAs(null, "balances", {}).catch(() => undefined);
        void p.plugin.call("balances", {}).catch(() => undefined);
        const calls = await sent(p, 3);
        expect(calls.map((m) => [m.method, m.as])).toEqual([
            ["credit", "alice"],
            ["balances", ""],
            ["balances", undefined],
        ]);
        expect("as" in calls[2]).toBe(false);
    });

    it("a refusal reaches the page as `another-account`", async () => {
        const { buildClientPluginMessage } = await import("@psibase/common-lib");
        const p = await page();
        p.state("live", "bob", 5);
        const asked = p.plugin.callAs("alice", "credit", {}).then(
            () => undefined,
            (e) => e,
        );
        const [call] = await sent(p, 1);
        window.dispatchEvent(
            new MessageEvent("message", {
                data: buildClientPluginMessage(call.channel, {
                    kind: "reply",
                    id: call.id,
                    ok: false,
                    source: "host",
                    code: "another-account",
                    message: "this app is entered as bob, not as alice: nothing was done",
                }),
                origin: new URL((document.getElementById("iframe-client-host") as HTMLIFrameElement).src).origin,
                source: p.frame as unknown as Window,
            }),
        );
        const error = await asked;
        expect(error.name).toBe("ClientPluginError");
        expect(error.code).toBe("another-account");
        expect(error.message).toBe("this app is entered as bob, not as alice: nothing was done");
    });
});
