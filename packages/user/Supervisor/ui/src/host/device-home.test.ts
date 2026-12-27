import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { expect, it, vi } from "vitest";
import { sealWhose } from "./seal";
import type { homeDevices } from "./device-home";

const fixture = vi.hoisted(() => ({ account: "alice", closed: vi.fn(), starts: [] as Parameters<typeof homeDevices>[0][] }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (env: unknown) => env }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        attach() {}
        detach() {}
        end() {}
        notBelow() {}
    },
}));
vi.mock("./session-reader", () => ({
    readSession: async () => ({ ok: true, session: { user: fixture.account, accounts: [fixture.account] } }),
}));
vi.mock("./device-home", () => ({
    homeDevices(opts: Parameters<typeof homeDevices>[0]) {
        fixture.starts.push(opts);
        return { close: fixture.closed };
    },
}));

it("only the signed-in Home channel starts sync, loses it on switch, and receives counts only", async () => {
    const domain = "net.example:8443";
    const origin = "https://supervisor." + domain;
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(origin + "/host.html?host=frame");
    Object.defineProperty(window, "origin", { configurable: true, value: origin });
    const { createClientPluginHost } = await import("./frame");
    const frame = createClientPluginHost(
        {
            identity: async () => ({ user: fixture.account, token: undefined }),
            seal: async () => ({ ok: false }),
            submit: async () => ({ block: 0, floor: 0 }),
        },
        Promise.resolve("chain"),
    );
    const source = { postMessage: vi.fn() };
    const ask = (app: string, channel: string, action = "open", view?: string) =>
        frame.handle({
            source,
            origin: "https://" + app + "." + domain,
            data: { type: CLIENT_PLUGIN_REQUEST, channel, action, ...(view ? { view } : {}) },
        } as unknown as MessageEvent);
    ask("chat", "dock");
    ask("home", "dock/home");
    ask("home", "dock/contacts", "open", "contacts");
    ask("home", "dock");
    await vi.waitFor(() => expect(fixture.starts).toHaveLength(1));
    const alice = fixture.starts[0];
    expect(alice.user).toBe("alice");
    const progress = { phase: "synced" as const, peers: 1, synced: true, online: true, sent: 3, received: 2 };
    alice.report(progress);
    expect(source.postMessage.mock.calls.at(-1)?.[0]).toMatchObject({
        channel: "dock",
        payload: { kind: "device-sync", user: "alice", phase: "synced", peers: 1 },
    });
    expect(source.postMessage.mock.calls.at(-1)?.[0].payload).not.toHaveProperty("received");
    fixture.account = "carol";
    await frame.reread("home");
    await vi.waitFor(() => expect(fixture.starts).toHaveLength(2));
    expect(fixture.closed).toHaveBeenCalledTimes(1);
    expect(fixture.starts[1].user).toBe("carol");
    source.postMessage.mockClear();
    alice.report(progress);
    expect(source.postMessage).not.toHaveBeenCalled();
    ask("home", "dock", "close");
    await vi.waitFor(() => expect(fixture.closed).toHaveBeenCalledTimes(2));
});

it("never offers device authentication through the page seal API", () => {
    for (const action of ["seal", "unseal"] as const)
        for (const channel of [{ app: "home" }, { app: "home", shell: "home" }]) {
            expect(
                sealWhose("home", channel, "alice", { action, name: "device-sync-v1", data: "00", as: "alice" }),
            ).toMatchObject({ ok: false, code: "refused" });
        }
});
