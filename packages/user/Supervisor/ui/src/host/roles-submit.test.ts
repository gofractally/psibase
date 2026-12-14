import { describe, expect, it } from "vitest";

import { ROLES_SUBMIT, ROLES_SUBMIT_REPLY, ROLE_ASK_MS, type RoleDoors, submitInRole, whyNotHanded } from "./roles-submit";

const doors = () => {
    const posted: any[] = [];
    let heard: ((data: unknown) => void) | undefined;
    const timers: { then: () => void; ms: number; live: boolean }[] = [];
    const d: RoleDoors = {
        post: (m) => void posted.push(m),
        hear: (h) => ((heard = h), () => (heard = undefined)),
        timer: (then, ms) => {
            const t = { then, ms, live: true };
            timers.push(t);
            return () => (t.live = false);
        },
    };
    return { d, posted, say: (m: object) => heard?.(m), timers, listening: () => heard !== undefined };
};
const ACTIONS = [{ service: "tokens", method: "credit", data: new Uint8Array([1, 255]) }];

describe("a client plugin's transaction while a role is in use", () => {
    it("asks the dock with the app, the person and the actions as hex", () => {
        const t = doors();
        void submitInRole(t.d, "wallet", "alice", ACTIONS);
        expect(t.posted).toHaveLength(1);
        expect(t.posted[0]).toMatchObject({ type: ROLES_SUBMIT, app: "wallet", user: "alice", actions: [{ service: "tokens", method: "credit", data: "01ff" }] });
    });
    it("no role: signed as before", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, role: false });
        expect(await p).toEqual({ role: false });
        expect(t.listening()).toBe(false);
    });
    it("no answer from the dock in time: signed as before", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        expect(t.timers[0].ms).toBe(ROLE_ASK_MS);
        t.timers[0].then();
        expect(await p).toEqual({ role: false });
    });
    it("a role: waits for the end, and the dock's later 'no role' does not make this frame sign", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        const id = t.posted[0].id;
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: true });
        expect(t.timers[0].live).toBe(false);
        // THE FAULT THIS HOLDS: a "no role" after the dock took the send would have it sent twice, once as the person.
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: false });
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: true, done: true, ok: true, result: "proposed", words: "as larimerllc" });
        expect(await p).toEqual({ role: true, ok: true, result: "proposed", words: "as larimerllc" });
    });
    it("a role, refused: the words, and never 'no role'", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        const id = t.posted[0].id;
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: true });
        t.say({ type: ROLES_SUBMIT_REPLY, id, role: true, done: true, ok: false, words: "It was not gone on with" });
        expect(await p).toEqual({ role: true, ok: false, words: "It was not gone on with" });
    });
    it("an answer to another asking is not heard", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        t.say({ type: ROLES_SUBMIT_REPLY, id: "other", role: true, done: true, ok: true, result: "sent" });
        t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, role: false });
        expect(await p).toEqual({ role: false });
    });
    it("a result that is not one of the two is a refusal", async () => {
        const t = doors();
        const p = submitInRole(t.d, "wallet", "alice", ACTIONS);
        t.say({ type: ROLES_SUBMIT_REPLY, id: t.posted[0].id, role: true, done: true, ok: true, result: "whatever" });
        expect(await p).toMatchObject({ role: true, ok: false });
    });
    it("evidence, joined transactions and the terminal page are not handed over", () => {
        expect(whyNotHanded({})).toBeUndefined();
        expect(whyNotHanded({ evidence: [{}] })).toMatch(/evidence/);
        expect(whyNotHanded({ joined: [{}] })).toMatch(/joined/);
        expect(whyNotHanded({ terminal: true })).toMatch(/terminal/);
        expect(whyNotHanded({ view: "wallet" })).toMatch(/terminal/);
    });
});
