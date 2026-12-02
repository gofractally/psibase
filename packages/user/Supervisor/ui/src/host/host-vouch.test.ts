// @vitest-environment node
// What the host does with the broker's host calls `vouch`, `unvouch` and
// `submit` (host.ts): the record of a standing permission is written only
// for a grant whose root is a call from a page of the granting service
// itself, and a transaction is handed on only after THE CHECK.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type SubmitRequest } from "./host";
import { memoryVouches } from "./vouches";

const turns = () => new Promise((r) => setTimeout(r, 5));
const made = (user = "alice") => {
    const vouches = memoryVouches();
    const submitted: SubmitRequest[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        vouches,
        submit: async (request: SubmitRequest) => (submitted.push(request), { id: "tx" }),
        query: async () => new TextEncoder().encode("{}"),
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
    };
    // (No broker runs here: what the host would answer it is recorded.)
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    const page = (app: string, root: number) => {
        const channel: Channel = { app, send: () => undefined };
        inner.open.set(root, { channel, id: 1 });
        return channel;
    };
    let last = 100;
    const call = (method: string, from: { app: string; origin: string; root: number }, args: unknown, extra: Partial<HostCall> = {}) => {
        const id = ++last;
        inner.hostCall({ id, from: from.app, notification: false, confirm: false, method, json: JSON.stringify(args), ...from, ...extra });
        return id;
    };
    const answerTo = async (id: number) => {
        await turns();
        return answers.find((a) => a.id === id);
    };
    return { host, vouches, submitted, page, call, answerTo };
};
const hex = "010203";

describe("the host's record of a standing permission", () => {
    it("is never written for an account-control service, though its own page asked: nothing is signed under one", async () => {
        for (const service of ["auth-sig", "accounts", "transact", "setcode", "staged-tx", "packages", "auth-new"]) {
            const h = made();
            h.page(service, 7);
            const id = h.call("vouch", { app: service, origin: service, root: 7 }, { service, app: "shop" });
            const answer = await h.answerTo(id);
            expect(answer?.method, service).toBe("error");
            expect(answer?.json, service).toMatch(/no standing permission of .* is recorded/);
            expect(h.vouches.all(), service).toEqual([]);
        }
    });
    it("is written when the granting service's plugin says so on a call from a page of that service", async () => {
        const h = made();
        h.page("tokens2", 7);
        const id = h.call("vouch", { app: "tokens2", origin: "tokens2", root: 7 }, { service: "tokens2", app: "shop" });
        expect((await h.answerTo(id))?.method).toBe("ok");
        expect(h.vouches.all()).toEqual([JSON.stringify(["c0ffee", "alice", "tokens2", "shop"])]);
        // Said again: nothing changes.
        h.call("vouch", { app: "tokens2", origin: "tokens2", root: 7 }, { service: "tokens2", app: "shop" });
        await turns();
        expect(h.vouches.all()).toHaveLength(1);
    });
    it("is NOT written: no page's call at the root, the call no longer open, a page of another app, a service that is not the caller's, nobody signed in", async () => {
        const h = made();
        h.page("shop", 7);
        h.page("tokens2", 8);
        const refused = [
            h.call("vouch", { app: "tokens2", origin: "tokens2", root: 0 }, { service: "tokens2", app: "shop" }),
            h.call("vouch", { app: "tokens2", origin: "tokens2", root: 99 }, { service: "tokens2", app: "shop" }),
            // The broker says the chain started at tokens2, and the host knows the page that made that call is shop's.
            h.call("vouch", { app: "tokens2", origin: "tokens2", root: 7 }, { service: "tokens2", app: "shop" }),
            h.call("vouch", { app: "tokens2", origin: "shop", root: 7 }, { service: "tokens2", app: "shop" }),
            // The record names another service than the plugin that says it.
            h.call("vouch", { app: "symbol", origin: "tokens2", root: 8 }, { service: "tokens2", app: "shop" }),
            h.call("vouch", { app: "tokens2", origin: "tokens2", root: 8 }, { service: "tokens2", app: "Not/An App" }),
        ];
        for (const id of refused) expect((await h.answerTo(id))?.method, String(id)).toBe("error");
        expect(h.vouches.all()).toEqual([]);
        const nobody = made("");
        nobody.page("tokens2", 7);
        const id = nobody.call("vouch", { app: "tokens2", origin: "tokens2", root: 7 }, { service: "tokens2", app: "shop" });
        expect((await nobody.answerTo(id))?.method).toBe("error");
        expect(nobody.vouches.all()).toEqual([]);
    });
    it("is removed when the plugin says none remains, on any chain or none, and again", async () => {
        const h = made();
        h.page("tokens2", 7);
        h.call("vouch", { app: "tokens2", origin: "tokens2", root: 7 }, { service: "tokens2", app: "shop" });
        h.call("vouch", { app: "tokens2", origin: "tokens2", root: 7 }, { service: "tokens2", app: "market" });
        await turns();
        // While serving shop's page (the permission was used up), with no page at all.
        const id = h.call("unvouch", { app: "tokens2", origin: "shop", root: 0 }, { service: "tokens2", app: "shop" });
        expect((await h.answerTo(id))?.method).toBe("ok");
        expect(h.vouches.all()).toEqual([JSON.stringify(["c0ffee", "alice", "tokens2", "market"])]);
        const again = h.call("unvouch", { app: "tokens2", origin: "tokens2", root: 0 }, { service: "tokens2", app: "shop" });
        expect((await h.answerTo(again))?.method).toBe("ok");
        // Another plugin cannot take tokens2's back.
        const other = h.call("unvouch", { app: "symbol", origin: "symbol", root: 0 }, { service: "tokens2", app: "market" });
        expect((await h.answerTo(other))?.method).toBe("error");
        expect(h.vouches.all()).toHaveLength(1);
    });
});

describe("a transaction the broker hands the host", () => {
    const submit = (h: ReturnType<typeof made>, from: { app: string; origin: string; root: number }, services: string[], extra: Partial<HostCall> = {}) =>
        h.call("submit", from, { actions: services.map((service) => ({ service, method: "act", data: hex })) }, extra);
    it("is handed on after THE CHECK: the page's own, with the broker's words", async () => {
        const h = made();
        h.page("shop", 7);
        const id = submit(h, { app: "shop", origin: "shop", root: 7 }, ["shop"]);
        expect((await h.answerTo(id))?.method).toBe("ok");
        expect(h.submitted).toHaveLength(1);
        expect(h.submitted[0]).toMatchObject({ confirm: false, under: undefined, fuel: 0, app: "shop", origin: "shop" });
        expect(h.submitted[0].channel.app).toBe("shop");
    });
    it("is refused, and nothing is handed on: another service's action, what needs confirmation, a permission the host has no record of", async () => {
        const h = made();
        h.page("shop", 7);
        const cases: [number, RegExp][] = [
            [submit(h, { app: "shop", origin: "shop", root: 7 }, ["shop", "tokens2"]), /another service is not signed for a page of shop unasked/],
            [submit(h, { app: "tokens2", origin: "shop", root: 7 }, ["tokens2"], { confirm: true }), /declined/],
            [submit(h, { app: "tokens2", origin: "shop", root: 7 }, ["tokens2"], { under: "tokens2" }), /holds no standing permission/],
            [submit(h, { app: "tokens2", origin: "shop", root: 7 }, ["tokens2"], { under: "tokens2", confirm: true }), /not both/],
            [submit(h, { app: "shop", origin: "shop", root: 0 }, ["shop"]), /no page asked/],
            [submit(h, { app: "shop", origin: "shop", root: 7 }, ["tokens2", "shop"], { fuel: 1 }), /not what the host obtained|exactly 2 actions/],
        ];
        for (const [id, why] of cases) {
            const answer = await h.answerTo(id);
            expect(answer?.method).toBe("error");
            expect(answer?.json).toMatch(why);
        }
        expect(h.submitted).toEqual([]);
    });
    it("under a standing permission: handed on once the host has recorded the grant, refused again once it is taken back", async () => {
        const h = made();
        h.page("tokens2", 5);
        h.page("shop", 7);
        const pay = () => submit(h, { app: "tokens2", origin: "shop", root: 7 }, ["tokens2"], { under: "tokens2" });
        expect((await h.answerTo(pay()))?.method).toBe("error");
        h.call("vouch", { app: "tokens2", origin: "tokens2", root: 5 }, { service: "tokens2", app: "shop" });
        await turns();
        expect((await h.answerTo(pay()))?.method).toBe("ok");
        expect(h.submitted).toHaveLength(1);
        expect(h.submitted[0]).toMatchObject({ under: "tokens2", app: "tokens2", origin: "shop" });
        h.call("unvouch", { app: "tokens2", origin: "tokens2", root: 5 }, { service: "tokens2", app: "shop" });
        await turns();
        expect((await h.answerTo(pay()))?.json).toMatch(/holds no standing permission/);
        expect(h.submitted).toHaveLength(1);
    });
});
