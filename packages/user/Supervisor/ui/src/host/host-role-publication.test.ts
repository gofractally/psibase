// @vitest-environment node
// THE PERSON'S KEYS ARE NOT PUBLISHED BY A TRANSACTION SENT IN A ROLE (host.ts, `submit`; ./publications.ts).
// The keys that wait to be published ride the person's next transaction, as actions added after what the plugins
// built. While this host's plugins are TOLD a role (`deps.told`) the transaction is wrapped and sent AS THE ROLE:
// the person's key actions must not be in it, and they must still be due for the person's next own transaction.
import { frame } from "./service-fixture";
import { describe, expect, it, vi } from "vitest";

import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps } from "./host";

// (The check of the bytes is consent.ts's own and has its own tests: here it lets the transaction through.)
vi.mock("./consent", async (original) => ({ ...(await original<typeof import("./consent")>()), checkSubmit: async () => undefined }));

const turns = () => new Promise((r) => setTimeout(r, 5));
const KEY_ACTION = { service: "key-roots", method: "publishAccount", data: [1, 2, 3] };

/** A host for alice, its plugins told `told` (undefined: the person), with one key publication due. */
const made = (told: string | undefined) => {
    const sent: { service: string; method: string }[][] = [];
    const due = { waiting: true, applied: 0 };
    const host = new ClientHost({
        user: "alice",
        ...(told ? { told } : {}),
        chain: "c0ffee",
        submit: async (request: { actions: { service: string; method: string }[] }) => (sent.push(request.actions.map((a) => ({ service: a.service, method: a.method }))), { ok: true }),
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        channels: Set<Channel>;
        pendingKeys: unknown;
        reachedFloor(): Promise<void>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, body: string | Uint8Array): void;
        fail(id: number, failure: unknown): void;
    };
    inner.answer = () => undefined;
    inner.fail = () => undefined;
    inner.reachedFloor = async () => undefined;
    // The publications, as ./publications.ts behaves at this seam: what is due rides a transaction it is ALLOWED on,
    // stays due where it is not, and is marked published when the transaction that carried it applied.
    inner.pendingKeys = {
        suffix: async (_app: string, _count: number, allowed: boolean) => (allowed && due.waiting ? { actions: [KEY_ACTION], account: true, carrier: "shop" } : { actions: [], account: false, carrier: "" }),
        applied: (added: { actions: unknown[] }) => {
            if (added.actions.length > 0) {
                due.waiting = false;
                due.applied += 1;
            }
        },
        failed: () => undefined,
    };
    const channel: Channel = { app: "shop", send: () => undefined };
    inner.channels.add(channel);
    inner.open.set(7, { channel, id: 1 });
    let last = 100;
    const submit = async () => {
        inner.hostCall({ id: ++last, notification: false, confirm: false, method: "submit", ...frame("submit", { actions: [{ service: "shop", method: "act", data: "00" }] }), from: "shop", app: "shop", origin: "shop", root: 7, fuel: 0 } as unknown as HostCall);
        await turns();
    };
    return { sent, due, submit, host };
};

describe("a transaction sent while the plugins are told a role, and the person's keys that wait to be published", () => {
    it("as the person: the keys ride the transaction, and are published when it applied", async () => {
        const h = made(undefined);
        await h.submit();
        expect(h.sent).toEqual([[{ service: "shop", method: "act" }, { service: "key-roots", method: "publishAccount" }]]);
        expect(h.due).toEqual({ waiting: false, applied: 1 });
    });

    it("IN A ROLE: the transaction carries no key-publication action, nothing is marked published, and the publication is still due", async () => {
        const h = made("larimerllc");
        await h.submit();
        // (The fault: the person's key actions added to what is wrapped and sent AS THE ROLE, and then marked published.)
        expect(h.sent).toEqual([[{ service: "shop", method: "act" }]]);
        expect(h.due).toEqual({ waiting: true, applied: 0 });
    });
});
