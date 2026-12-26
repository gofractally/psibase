// @vitest-environment node
import type { AppKeyRequest } from "./app-keys";
import type { HostCall } from "./broker";

import { describe, expect, it } from "vitest";

import { type Channel, ClientHost, type HostDeps } from "./host";

const chain = "ab".repeat(32);
const args = {
    account: "alice",
    expected: "public",
    repository: "demo",
    payload: [0, 128, 255],
};
async function invoke(
    extra: Partial<HostCall> = {},
    role?: string,
    reads = false,
    page = true,
) {
    const requests: AppKeyRequest[] = [];
    const replies: string[] = [];
    const host = new ClientHost({
        user: "alice",
        chain,
        told: role,
        appKeys: async (request: AppKeyRequest) => {
            requests.push(request);
            return { ok: true, value: "signed" };
        },
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps) as unknown as {
        open: Map<number, { channel: Channel; reads?: true; id: number }>;
        channels: Set<Channel>;
        answer(id: number, method: string, json: string): void;
        hostCall(call: HostCall): void;
    };
    host.answer = (_, method) => replies.push(method);
    const channel: Channel = { app: "pside", page, send: () => undefined };
    host.channels.add(channel);
    host.open.set(1, {
        channel,
        id: 1,
        ...(reads ? { reads: true as const } : {}),
    });
    host.hostCall({
        from: "git",
        app: "git",
        origin: "pside",
        id: 1,
        root: 1,
        method: "git_sign_commit",
        notification: false,
        confirm: false,
        own: false,
        json: JSON.stringify(args),
        ...extra,
    } as HostCall);
    await new Promise((resolve) => setTimeout(resolve, 5));
    return { requests, replies };
}

describe("Git in Supervisor", () => {
    it("binds Git's inter-app request to the page and chain, with no private keys", async () => {
        for (const kind of ["commit", "tag"]) {
            expect(await invoke({ method: "git_sign_" + kind })).toEqual({
                requests: [
                    {
                        op: "git-review",
                        app: "pside",
                        kind,
                        chain,
                        repository: "demo",
                        expected: "public",
                        payload: "0080ff",
                    },
                ],
                replies: ["ok"],
            });
        }
        expect((await invoke({ method: "git_public_key" })).requests).toEqual([
            { op: "ks/git-public-key", chain },
        ]);
    });
    it("does not open Vault for stale, background, role, wrong account, view or read-only calls", async () => {
        for (const extra of [
            { root: 2 },
            { root: 0 },
            { from: "git/view" },
            { app: "another" },
            { origin: "other" },
            { notification: true },
            { json: JSON.stringify({ ...args, account: "bob" }) },
        ])
            expect((await invoke(extra)).requests).toEqual([]);
        expect((await invoke({}, "team")).requests).toEqual([]);
        expect((await invoke({}, undefined, true)).requests).toEqual([]);
        expect((await invoke({}, undefined, false, false)).requests).toEqual(
            [],
        );
    });
});
