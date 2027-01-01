// @vitest-environment node
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const VAULT = "https://vault.net.test";

let workers: { posted: { message: unknown; transfer: unknown[] }[] }[];
let heard: (event: { source: unknown; origin: string; data: unknown; ports: unknown[] }) => void;
const parent = { the: "vault's frame" };

vi.mock("./runner-worker.ts?worker&inline", () => ({
    default: class {
        posted: { message: unknown; transfer: unknown[] }[] = [];
        constructor() {
            workers.push(this);
        }
        postMessage(message: unknown, transfer: unknown[]) {
            this.posted.push({ message, transfer });
        }
    },
}));

beforeEach(async () => {
    workers = [];
    vi.stubGlobal("window", { parent, addEventListener: (kind: string, listener: typeof heard) => kind === "message" && (heard = listener) });
    vi.stubGlobal("location", { origin: VAULT });
    vi.resetModules();
    await import("./runner-page");
});
afterEach(() => vi.unstubAllGlobals());

const port = { the: "port" };
const hand = (over: Partial<Parameters<typeof heard>[0]> = {}) => heard({ source: parent, origin: VAULT, data: { type: "vault-runner-port" }, ports: [port], ...over });

describe("the runner's page", () => {
    it("starts its worker when the vault's frame above hands it a port, and gives the worker the port", () => {
        expect(workers).toEqual([]);
        hand();
        expect(workers).toHaveLength(1);
        expect(workers[0].posted).toEqual([{ message: { port }, transfer: [port] }]);
    });

    it.each([
        ["a window that is not the one above", { source: { another: "window" } }],
        ["another origin", { origin: "https://notes.net.test" }],
        ["no origin", { origin: "null" }],
        ["another message", { data: { type: "vault-request" } }],
        ["no port", { ports: [] }],
    ])("takes nothing from %s", (_what, over) => {
        hand(over);
        expect(workers).toEqual([]);
    });

    it("takes one port and no second", () => {
        hand();
        hand({ ports: [{ another: "port" }] });
        expect(workers).toHaveLength(1);
        expect(workers[0].posted).toHaveLength(1);
    });
});
