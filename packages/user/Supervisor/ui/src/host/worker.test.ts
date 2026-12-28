// @vitest-environment node
// WHAT THE HOST'S WORKER GIVES THE SHARED HOST FOR THE CHECK OF ITS TOKEN (./worker.ts, the fourth it hands
// `serveHost`): that it gives one at all, and that it is `stillTaken` (./still-taken.ts) itself. What that check asks
// the node and what each answer comes to is held in ./still-taken.test.ts; what the shared host DOES with each
// answer in ./remote.test.ts, which hands `serveHost` a check of its own.
//
// The worker's file is loaded as it is. What it starts when it is loaded is stood in for: the broker's file is not
// fetched, and `serveHost` only keeps what it was handed.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const handed = vi.hoisted(() => ({ toServeHost: [] as unknown[][] }));
vi.mock("./remote", async (original) => ({
    ...(await original<typeof import("./remote")>()),
    serveHost: (...given: unknown[]) => (handed.toServeHost.push(given), () => undefined),
}));
vi.mock("./deps", () => ({ loadBroker: async () => undefined, makeDeps: async () => ({}) }));
vi.mock("./host", () => ({ ClientHost: class {} }));

/** The worker, loaded anew: what it handed `serveHost`. */
const worker = async () => {
    handed.toServeHost.length = 0;
    vi.resetModules();
    await import("./worker");
    return handed.toServeHost;
};

beforeEach(() => vi.stubGlobal("self", { location: { href: "https://supervisor.example/assets/worker.js" }, close: vi.fn() }));
afterEach(() => vi.unstubAllGlobals());

describe("the check of the host's token, as the worker gives it to the shared host", () => {
    it("IS GIVEN, AND IS `stillTaken` ITSELF: the worker serves one shared host, and hands it that check (without one a frame that joins has the host's token checked by nobody)", async () => {
        const given = await worker();
        expect(given.length).toBe(1);
        // (Asked for after the worker was loaded: the same module the worker itself was given.)
        const { stillTaken } = await import("./still-taken");
        expect(typeof stillTaken).toBe("function");
        expect(given[0][3]).toBe(stillTaken);
    });
});
