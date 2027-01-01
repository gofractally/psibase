import { vi } from "vitest";

import { heldName, hex } from "./held-name";

// THE NODE, FOR EVERY TEST THAT PLAYS NONE OF ITS OWN: every request is answered 200. Read as JSON, the answer says
// the dependency service knows no service. Read as bytes it is empty, but for ONE question: the legacy frame's for
// the network's name, which it asks as it is loaded (../utils.ts, a prepared query). That request is answered as the
// branding service answers it on a chain where no name was set, so a frame loaded by any test has a name. The
// request and the answer are the service's own, read from its file and not copied (./held-name.ts).
vi.stubGlobal(
    "fetch",
    vi.fn(async (_input?: unknown, init?: { body?: unknown }) => ({
        ok: true,
        json: async () => ({ data: { depsFor: null } }),
        arrayBuffer: async () => (init?.body instanceof Uint8Array && hex(init.body) === heldName.request ? heldName.unset.answer().buffer : new ArrayBuffer(0)),
    })),
);

// Baseline Supervisor tests run in happy-dom, which has no browser lock manager.
// Dedicated transaction-lock tests below exercise queueing and failure paths.
Object.defineProperty(navigator, "locks", { configurable: true, value: {
    request: async (_name: string, _options: unknown, run: () => Promise<unknown>) => run(),
} });
