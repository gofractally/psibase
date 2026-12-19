// THE LOG OF WHAT THIS BROWSER SENT, AT THE SUPERVISOR'S FRAME (frame.ts `handle`): a page's `signed` is answered by
// the frame itself, for the app of the page's ORIGIN and whom its host runs as; and the dock's actions on who may
// read are taken from the dock's top page only. (The rules themselves: signed-reader.test.ts. A person signed in
// and the question put to them: frame-signed-ask.test.ts.)
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, CLIENT_HOST_ANSWERS, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { beforeAll, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";

const hosts = vi.hoisted(() => ({ attached: [] as unknown[] }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        attach(channel: Channel) {
            hosts.attached.push(channel);
        }
        detach() {}
        notBelow() {}
        end() {}
    },
}));

const NETWORK = "net.example:8443";
const turns = () => new Promise((r) => setTimeout(r, 20));
const until = async (there: () => boolean) => {
    for (let i = 0; i < 250 && !there(); ++i) await turns();
};
const pageWindow = () => {
    const got: { message: any; to: string }[] = [];
    return { got, window: { postMessage: (message: unknown, to: string) => void got.push({ message, to }) } as unknown as Window };
};

let handle: (event: MessageEvent) => void;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    const { createClientPluginHost } = await import("./frame");
    handle = createClientPluginHost({ identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve("c0ffee")).handle;
});
const from = (app: string, source: Window | null, more: object, channel = "c") =>
    handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, ...more }, origin: `https://${app}.${NETWORK}`, source } as unknown as MessageEvent);

describe("a page's `signed` at the supervisor's frame", () => {
    it("is a request of the page library, and the frame says it answers it", () => {
        expect(CLIENT_HOST_ANSWERS).toContain("signed");
        const ask = (more: object) => isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "signed", id: 1, as: "alice", ...more });
        expect(ask({})).toBe(true);
        expect(ask({ before: 5, limit: 20 })).toBe(true);
        expect(ask({ at: 5, name: "aa00000005" })).toBe(true);
        expect(ask({ as: 7 })).toBe(false);
        expect(ask({ before: "5" })).toBe(false);
        expect(ask({ id: "1" })).toBe(false);
    });
    it("with nobody signed in on the page, nothing is read: the answer says so, to the page's own window and origin", async () => {
        const page = pageWindow();
        from("activity", page.window, { action: "open" });
        await until(() => hosts.attached.some((c) => (c as Channel).app === "activity"));
        from("activity", page.window, { action: "signed", id: 9, as: "alice" });
        await until(() => page.got.some((g) => g.message.payload?.kind === "signed"));
        const told = page.got.find((g) => g.message.payload?.kind === "signed")!;
        expect(told.to).toBe(`https://activity.${NETWORK}`);
        expect(told.message).toMatchObject({ type: CLIENT_PLUGIN_MESSAGE, channel: "c", payload: { kind: "signed", id: 9, ok: false, code: "another-account" } });
    });
    it("on a channel that is not open, or from another window than the one that opened it, nothing is answered", async () => {
        const page = pageWindow();
        const other = pageWindow();
        from("wallet", page.window, { action: "open" }, "w");
        await until(() => hosts.attached.some((c) => (c as Channel).app === "wallet"));
        from("wallet", other.window, { action: "signed", id: 1, as: "alice" }, "w");
        from("forum", other.window, { action: "signed", id: 1, as: "alice" }, "w");
        from("wallet", page.window, { action: "signed", id: 1, as: "alice" }, "never-opened");
        await turns();
        expect(other.got).toEqual([]);
        expect(page.got.filter((g) => g.message.payload?.kind === "signed")).toEqual([]);
    });
});

describe("the dock's actions on who may read, at the frame", () => {
    it("from an app's page, whatever it names its channel, the leave is refused and the page is told only that", async () => {
        const page = pageWindow();
        from("activity", page.window, { action: "signed-allow", id: 4, app: "activity", asked: { app: "activity", shown_ms: 5000 } }, "dock/activity");
        await until(() => page.got.length > 0);
        expect(page.got).toHaveLength(1);
        expect(page.got[0].to).toBe(`https://activity.${NETWORK}`);
        expect(page.got[0].message).toMatchObject({ type: CLIENT_PLUGIN_MESSAGE, channel: "dock/activity", action: "reply", id: 4, ok: false, why: "not-the-dock" });
    });
    it("from the dock's origin in a window that is not this frame's top, the same", async () => {
        const page = pageWindow();
        from("home", page.window, { action: "signed-leave", id: 5 }, "dock/activity");
        await until(() => page.got.length > 0);
        expect(page.got[0].message).toMatchObject({ id: 5, ok: false, why: "not-the-dock" });
    });
});
