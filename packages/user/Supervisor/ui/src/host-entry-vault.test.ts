// THE HOST-ONLY FRAME'S TWO WAYS TO THE VAULT'S FRAME (host-entry.ts), as it wires them for the host of client
// plugins (host/frame.ts): what a plugin's host call asks (`appKeys`) holds its bytes as bytes and is handed to the
// vault's frame AS IT IS, and so is the answer; a page's `seal`, whose protocol hands its data as hex, goes through
// the door for text (vault-door.ts). The vault's frame and the host are stood in for: what is held is which of the
// two ways each takes.
import { beforeAll, describe, expect, it, vi } from "vitest";

const stood = vi.hoisted(() => ({ request: vi.fn(), services: undefined as unknown }));
vi.mock("./vault-client", () => ({ vaultRequest: stood.request }));
vi.mock("./host/chain-id", () => ({ askChainId: async () => "c0ffee" }));
vi.mock("./host/frame", () => ({
    createClientPluginHost: (services: unknown) => {
        stood.services = services;
        return { handle: () => undefined, serves: () => false, reread: async () => false };
    },
}));

type Services = {
    appKeys(account: string, request: Record<string, unknown>): Promise<unknown>;
    seal(op: "ks/seal" | "ks/open", account: string, app: string, name: string, data: string): Promise<unknown>;
};
const services = () => stood.services as Services;

describe("the host-only frame asks the vault's frame", () => {
    beforeAll(async () => {
        await import("./host-entry");
    });

    // FAULT CAUGHT: a plugin's call is sent through the door for text, which reads hex and refuses bytes (nothing
    // reaches the vault), or its answer's bytes are made text on the way back.
    it("WITH BYTES for a plugin's host call, as Supervisor's own `host` and for the frame's account: the request as it is, and the answer as it came", async () => {
        const [digest, context, signature] = [new Uint8Array(32).fill(0x33), Uint8Array.of(0xaa, 0xbb), new Uint8Array(64).fill(0xcd)];
        stood.request.mockResolvedValueOnce({ ok: true, value: { signatures: [signature] } });
        const said = await services().appKeys("alice", { op: "ks/app-sign", app: "notes", items: [{ digest, context }] });
        expect({ asked: stood.request.mock.calls, said }).toEqual({
            asked: [["host", "host", { op: "ks/app-sign", app: "notes", account: "alice", items: [{ digest, context }] }]],
            said: { ok: true, value: { signatures: [signature] } },
        });
    });

    // FAULT CAUGHT: a page's hex is handed to the vault's frame as text (which it refuses), or the sealed bytes are
    // handed to the page as an array where its protocol reads hex.
    it("THROUGH THE DOOR FOR TEXT for a page's `seal`: its hex is bytes in the message, and the answer's bytes are hex for the page", async () => {
        stood.request.mockResolvedValueOnce({ ok: true, value: { sealed: Uint8Array.of(1, 0xab) } });
        const said = await services().seal("ks/seal", "alice", "notes", "prefs", "00ff");
        expect({ asked: stood.request.mock.calls.at(-1), said }).toEqual({
            asked: ["host", "host", { op: "ks/seal", account: "alice", app: "notes", name: "prefs", data: Uint8Array.of(0, 0xff) }],
            said: { ok: true, value: { sealed: "01ab" } },
        });
    });
});
