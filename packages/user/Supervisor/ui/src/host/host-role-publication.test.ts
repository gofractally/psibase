// @vitest-environment node
// THE PERSON'S KEYS ARE NOT PUBLISHED BY A TRANSACTION SENT IN A ROLE (host.ts, `submit`; ./publications.ts).
// The keys that wait to be published ride the person's next transaction, as actions added after what the plugins
// built. While this host's plugins are TOLD a role (`deps.told`) the transaction is wrapped and sent AS THE ROLE:
// the person's key actions must not be in it, and they must still be due for the person's next own transaction.
import { describe, expect, it, vi } from "vitest";

import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps } from "./host";
import { handedOut } from "../test/handed-out";
import { byNumber, channelOf } from "../test/named";

// (The check of the bytes is consent.ts's own and has its own tests: here it lets the transaction through.)
vi.mock("./consent", async (original) => ({ ...(await original<typeof import("./consent")>()), checkSubmit: async () => undefined }));

const turns = () => new Promise((r) => setTimeout(r, 5));
/** The publication's action and the plugin's own, as the host holds an action: the service and the method by number. */
const KEY_ACTION = byNumber({ service: "key-roots", method: "publishAccount", data: Uint8Array.of(1, 2, 3) });
const OWN_ACTION = byNumber({ service: "shop", method: "act", data: Uint8Array.of(0) });
/** Which action it is: its two numbers. */
const which = (a: { service: bigint; method: bigint }) => ({ service: a.service, method: a.method });

/** A host for alice, its plugins told `told` (undefined: the person), with one key publication due. */
const made = (told: string | undefined) => {
    const sent: { service: bigint; method: bigint }[][] = [];
    const due = { waiting: true, applied: 0 };
    const host = new ClientHost({
        user: "alice",
        ...(told ? { told } : {}),
        chain: "c0ffee",
        submit: async (request: { actions: { service: bigint; method: bigint }[] }) => (sent.push(request.actions.map(which)), { ok: true }),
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
        answer(id: number, method: string, json: string): void;
        applied(id: number, packed: Uint8Array): void;
        fail(id: number, failure: unknown): void;
    };
    // (No broker runs here, and nothing the host would answer it is looked at.)
    inner.answer = () => undefined;
    inner.applied = () => undefined;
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
    const channel: Channel = channelOf({ app: "shop", send: () => undefined });
    inner.channels.add(channel);
    inner.open.set(7, { channel, id: 1 });
    let last = 100;
    // (The transaction as the broker hands one out, one packed record: ../test/handed-out.ts writes it.)
    const submit = async () => {
        inner.hostCall(handedOut({ id: ++last, notification: false, confirm: false, method: "submit", json: JSON.stringify({ actions: [{ service: "shop", method: "act", data: "00" }] }), from: "shop", app: "shop", origin: "shop", root: 7, own: true }));
        await turns();
    };
    return { sent, due, submit, host };
};

describe("a transaction sent while the plugins are told a role, and the person's keys that wait to be published", () => {
    it("as the person: the keys ride the transaction, and are published when it applied", async () => {
        const h = made(undefined);
        await h.submit();
        expect(h.sent).toEqual([[which(OWN_ACTION), which(KEY_ACTION)]]);
        expect(h.due).toEqual({ waiting: false, applied: 1 });
    });

    it("IN A ROLE: the transaction carries no key-publication action, nothing is marked published, and the publication is still due", async () => {
        const h = made("larimerllc");
        await h.submit();
        // (The fault: the person's key actions added to what is wrapped and sent AS THE ROLE, and then marked published.)
        expect(h.sent).toEqual([[which(OWN_ACTION)]]);
        expect(h.due).toEqual({ waiting: true, applied: 0 });
    });
});
