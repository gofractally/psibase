// @vitest-environment node
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeJar } from "../browser.testkit";

type Frame = { attributes: Record<string, string>; hidden: boolean; src: string; removed: boolean; loaded?: () => void; contentWindow: { posted: { message: unknown; to: string; transfer: unknown[] }[]; postMessage: (message: unknown, to: string, transfer: unknown[]) => void } };

let workerSays: (event: { data: unknown }) => void;
let saidAbove: unknown[];
let frames: Frame[];
let appended: Frame[];

beforeEach(async () => {
    saidAbove = [];
    frames = [];
    appended = [];
    const parent = { postMessage: (reply: unknown) => saidAbove.push(reply) };
    const window = { addEventListener: () => undefined, parent, top: parent };
    const document = Object.assign(fakeJar().document(), {
        createElement: (tag: string) => {
            expect(tag).toBe("iframe");
            const posted: Frame["contentWindow"]["posted"] = [];
            const frame: Frame & { setAttribute: (name: string, value: string) => void; addEventListener: (kind: string, heard: () => void) => void; remove: () => void } = {
                attributes: {},
                hidden: false,
                src: "",
                removed: false,
                contentWindow: { posted, postMessage: (message, to, transfer) => posted.push({ message, to, transfer }) },
                setAttribute: (name, value) => void (frame.attributes[name] = value),
                addEventListener: (kind, heard) => kind === "load" && (frame.loaded = heard),
                remove: () => void (frame.removed = true),
            };
            frames.push(frame);
            return frame;
        },
        body: { append: (frame: Frame) => appended.push(frame) },
    });
    vi.stubGlobal("window", window);
    vi.stubGlobal("document", document);
    vi.stubGlobal("location", { protocol: "https:", host: "vault.net.test" });
    vi.stubGlobal(
        "Worker",
        class {
            set onmessage(taken: (event: { data: unknown }) => void) {
                workerSays = taken;
            }
            postMessage() {}
        },
    );
    vi.resetModules();
    await import("../frame");
});
afterEach(() => vi.unstubAllGlobals());

describe("the vault's frame and the sealed runner", () => {
    it("makes one walled, unseen frame of the runner's page when the worker asks, and hands it the worker's port once it has loaded", () => {
        const port = { the: "port" };
        workerSays({ data: { runner: "make", port } });
        expect(frames).toHaveLength(1);
        expect(appended).toEqual(frames);
        expect(frames[0]).toMatchObject({ attributes: { sandbox: "allow-scripts" }, hidden: true, src: "/runner.html" });
        expect(frames[0].contentWindow.posted).toEqual([]);
        frames[0].loaded!();
        expect(frames[0].contentWindow.posted).toEqual([{ message: { type: "vault-runner-port" }, to: "*", transfer: [port] }]);
        expect(saidAbove).toEqual([{ type: "vault-ready" }]);
    });

    it("removes the runner's frame when the worker says to, and the one before when another is made", () => {
        workerSays({ data: { runner: "make", port: {} } });
        workerSays({ data: { runner: "make", port: {} } });
        expect(frames.map((frame) => frame.removed)).toEqual([true, false]);
        workerSays({ data: { runner: "drop" } });
        expect(frames.map((frame) => frame.removed)).toEqual([true, true]);
        workerSays({ data: { runner: "drop" } });
        expect(frames).toHaveLength(2);
    });

    it("passes the worker's answers on to Supervisor as before", () => {
        workerSays({ data: { id: "7", ok: true, value: { result: new Uint8Array([1, 2]), sealed: [] } } });
        expect(saidAbove).toEqual([{ type: "vault-ready" }, { type: "vault-reply", id: "7", ok: true, value: { result: new Uint8Array([1, 2]), sealed: [] } }]);
        expect(frames).toEqual([]);
    });
});
