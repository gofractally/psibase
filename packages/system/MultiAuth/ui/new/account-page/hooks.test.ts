// THE SHARED ACCOUNT'S HOOKS MODULE (../src/account-hooks.js):
// - where it carries what an action would do from the service's plugin to the page: whole, and never with words of
//   its own (the decoding itself is the plugin's: ../../plugin/tests/logic.rs);
// - where it sends what is approved: THE ACCOUNT'S OWN SEND first, one call of the plugin with the proposal's
//   account; "the account is out of fuel" is ANSWERED where the plugin marks it so, and by that mark alone; the
//   person's own send is another call, made only when asked for. (What the chain does with either, and who is
//   billed: ../../service/src/tests/billing.rs. What makes the mark: ../../plugin/tests/logic.rs.)
/* eslint-disable @typescript-eslint/no-explicit-any */
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { world } from "./world";

const { hooks } = (await import("../src/account-hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => Promise<any>> };

const ACTION = { sender: "larimer1", service: "auth-multi", method: "setRecord", rawData: new Uint8Array([1, 2, 3]) };
/** What the plugin's `describe` answers (plugin/wit/world.wit `described`), as the supervisor hands it on. */
const DESCRIBED = {
    known: true,
    title: "Change who controls larimer1: 2 of 3, 3 listed, public",
    sections: [
        {
            title: "People",
            lines: [
                { name: "alice", value: "Approve", now: undefined, change: "", label: "", labelNow: undefined },
                { name: "bob", value: "Approve", now: "Propose", change: "changed", label: "books", labelNow: "" },
                { name: "erin", value: "Taken out", now: "View", change: "removed", label: "", labelNow: undefined },
            ],
        },
        { title: "Rules", lines: [{ name: "Public", value: "Yes", now: "No", change: "changed", label: "", labelNow: undefined }] },
    ],
    cautions: ["larimer1 would be public."],
    quoted: undefined,
    says: undefined,
    compared: true,
};
let calls: any[] = [];
beforeEach(() => {
    calls = [];
    world.preLoadPlugins = async () => {};
    world.read = async () => undefined;
    world.functionCall = async (call) => {
        calls.push(call);
        return structuredClone(DESCRIBED);
    };
});

describe("what an action would do", () => {
    it("is asked of the service's own plugin, once, with the action as it is", async () => {
        await hooks.describe(ACTION);
        expect(calls).toEqual([{ service: "auth-multi", plugin: "plugin", intf: "api", method: "describe", params: [ACTION] }]);
    });

    it("reaches the page whole: every section, every line, what it is now, how it differs, whose label", async () => {
        const told = await hooks.describe(ACTION);
        expect(told).toEqual({
            title: DESCRIBED.title,
            unknown: false,
            says: undefined,
            quoted: undefined,
            sections: [
                {
                    title: "People",
                    lines: [
                        { name: "alice", value: "Approve", now: undefined, change: "", label: "", labelNow: undefined },
                        { name: "bob", value: "Approve", now: "Propose", change: "changed", label: "books", labelNow: "" },
                        { name: "erin", value: "Taken out", now: "View", change: "removed", label: "", labelNow: undefined },
                    ],
                },
                { title: "Rules", lines: [{ name: "Public", value: "Yes", now: "No", change: "changed", label: "", labelNow: undefined }] },
            ],
            cautions: ["larimer1 would be public."],
            compared: true,
        });
    });

    it("carries what the plugin could not describe as unknown, with the other service's line and quoted words apart", async () => {
        world.functionCall = async () => ({ known: false, title: "tokens: credit", sections: [], cautions: [], quoted: "for the invoice", says: "Send 500 psi to dave", compared: true });
        const told = await hooks.describe({ ...ACTION, service: "tokens", method: "credit" });
        expect(told).toMatchObject({ title: "tokens: credit", unknown: true, says: "Send 500 psi to dave", quoted: "for the invoice", sections: [] });
        world.functionCall = async () => ({ ...structuredClone(DESCRIBED), compared: false });
        expect((await hooks.describe(ACTION)).compared).toBe(false);
    });

    it("is said by the service alone where the method's number gives no name (`#...`), when the plugin gives no answer", async () => {
        world.functionCall = async () => {
            throw new Error("the plugin is not there");
        };
        expect((await hooks.describe({ ...ACTION, service: "tokens", method: "#jnt2tw77jegaz" })).title).toBe("tokens");
    });

    it("is unknown, by service and method, when the plugin gives no answer: nothing is made up", async () => {
        const plain = { title: "auth-multi: setRecord", unknown: true, sections: [], cautions: [], compared: true };
        world.functionCall = async () => {
            throw new Error("the plugin is not there");
        };
        expect(await hooks.describe(ACTION)).toEqual(plain);
        world.functionCall = async () => structuredClone(DESCRIBED);
        world.preLoadPlugins = async () => {
            throw new Error("no such plugin");
        };
        expect(await hooks.describe(ACTION)).toEqual(plain);
    });
});

describe("the send of a proposal that has its approvals", () => {
    /** The person signed in, and the proposal's account: each by its name, as a read says an account. */
    const ME = "tkpklnzl";
    const ACCOUNT = "our-team-of-2026-treasur";
    /**
     * WHAT WAITS, AS THE CLIENT PLUGIN ANSWERS A COMMAND'S LIVE QUERY when it is opened: `waits()` names the answer
     * the plugin wrote for that state, for this person and account, in its own tests (../src/fixtures/waiting.names.*,
     * kept by ../../../client-plugin/tests/page_queries.rs). A command that was taken is done when such an answer
     * shows what it did (commands-live.test.ts holds that part); what is held here is what it sends, and answers.
     */
    const answering = (waits: () => string) => {
        world.plugin = {
            live: (_query, onItem) => {
                let open = true;
                queueMicrotask(() => open && onItem({ block: 43, pending: false, followed: true, answer: new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../src/fixtures", `${waits()}.bin`))) }));
                return () => void (open = false);
            },
            onState: (handler) => (handler({ status: "live", user: ME, reason: "" }), () => {}),
            onSession: () => () => {},
        };
    };
    /** A proposal as the client plugin gives one to a page (`proposal`): approved by enough, not sent. */
    const held = (over: Record<string, unknown> = {}) => ({
        id: "31",
        account: ACCOUNT,
        on_behalf_of: [],
        points_at: "0",
        proposer: "alice",
        reason: "",
        proposed: "2026-12-14T02:15:00",
        expires: "2026-12-21T02:15:00",
        expired: false,
        control: false,
        approved: [{ member: "alice", when: "2026-12-14T02:15:00" }, { member: "carol", when: "2026-12-14T03:15:00" }, { member: ME, when: "2026-12-14T04:15:00" }],
        rejected: [],
        can_still_approve: [],
        approvals_needed: "3",
        approvals: "3",
        complete: true,
        steps: [],
        // (What its actions are sent as is another account: the send itself is the proposal's own account's.)
        sent_as: "larimer1",
        actions: [],
        ...over,
    });
    /** An error of a plugin as a failed call carries it (common-lib errors.ts, `PluginError`): who made it, and its words. */
    const pluginError = (service: string, plugin: string, message: string) => Object.assign(new Error(message), { name: "PluginError", pluginId: { service, plugin } });
    /** THE MARK: the service's own plugin's error of the kind `out-of-fuel` (plugin/src/errors.rs, `OutOfFuel`). */
    const marked = () => pluginError("auth-multi", "plugin", `out-of-fuel: ${ACCOUNT} is out of fuel`);
    /** The plugin's calls, each answered (or failed) in turn by `answers`; a call that goes through sends the proposal. */
    const sending = async (answers: (Error | null)[], now: Record<string, unknown> | null = held()) => {
        world.read = async (method) => (method === "proposal" ? now : []);
        answering(() => (now ? "waiting.names.own-approved.answer" : "waiting.names.gone.answer"));
        world.functionCall = async (call) => {
            calls.push(call);
            const answer = answers.shift();
            if (answer === undefined) throw new Error(`a call nobody asked for: ${call.method}`);
            if (answer) throw answer;
            now = null;
        };
        // (Who the page asked about: the person signed in.)
        await hooks.awaiting(ME);
    };

    it("is the account's own send: ONE call of the service's plugin, with the proposal's account and its number, answered as sent", async () => {
        await sending([null]);
        expect(await hooks.sendPreApproved(31)).toStrictEqual({ sent: true });
        expect(calls).toEqual([{ service: "auth-multi", plugin: "plugin", intf: "api", method: "sendPreApproved", params: [ACCOUNT, 31n] }]);
    });

    it("where the plugin marks it \"out of fuel\" that is answered, with the proposal's account; nothing is thrown, and nothing more is sent", async () => {
        await sending([marked()]);
        expect(await hooks.sendPreApproved(31)).toStrictEqual({ sent: false, outOfFuel: ACCOUNT });
        expect(calls.map((call) => [call.method, call.params])).toEqual([["sendPreApproved", [ACCOUNT, 31n]]]);
    });

    it("goes by the plugin's mark alone: the network's own words, the same words from anybody else, and every other refusal are thrown as they came", async () => {
        for (const failure of [
            // The host's error for a send the node refused, with the resource service's own sentence.
            pluginError("supervisor", "roles", `node-refused: ${ACCOUNT} has insufficient resource balance`),
            pluginError("auth-multi", "plugin", `node-refused: ${ACCOUNT} has insufficient resource balance`),
            // The mark's words from another service's plugin, from another plugin of this service, from nobody.
            pluginError("tokens", "plugin", `out-of-fuel: ${ACCOUNT} is out of fuel`),
            pluginError("auth-multi", "other", `out-of-fuel: ${ACCOUNT} is out of fuel`),
            new Error(`out-of-fuel: ${ACCOUNT} is out of fuel`),
            // The kind somewhere else in this plugin's words than where a kind stands.
            pluginError("auth-multi", "plugin", `chain: out-of-fuel: ${ACCOUNT} is out of fuel`),
            pluginError("auth-multi", "plugin", `${ACCOUNT} is out of fuel`),
            // Another refusal.
            pluginError("supervisor", "roles", "node-refused: proposal expired"),
            new Error("declined: you did not approve"),
        ]) {
            calls = [];
            await sending([failure]);
            await expect(hooks.sendPreApproved(31), failure.message).rejects.toBe(failure);
            expect(calls.map((call) => call.method), failure.message).toEqual(["sendPreApproved"]);
        }
    });

    it("a proposal that is not open any more is not sent at all", async () => {
        await sending([], null);
        await expect(hooks.sendPreApproved(31)).rejects.toThrow("That proposal is not open any more.");
        expect(calls).toEqual([]);
    });

    it("the person's own send is ONE call, with the proposal's number and nothing else, and what it is refused for is thrown as it came", async () => {
        await sending([null]);
        expect(await hooks.payAndSend(31)).toBeUndefined();
        expect(calls).toEqual([{ service: "auth-multi", plugin: "plugin", intf: "api", method: "payAndSend", params: [31n] }]);
        // (Its own "out of fuel" would be the person's: never answered as the account's.)
        for (const failure of [marked(), pluginError("transact", "plugin", `${ME} has insufficient resource balance`)]) {
            calls = [];
            await sending([failure]);
            await expect(hooks.payAndSend(31), failure.message).rejects.toBe(failure);
            expect(calls.map((call) => call.method), failure.message).toEqual(["payAndSend"]);
        }
    });

    it("the approval is the person's own, alone: one call, and it sends nothing after it", async () => {
        const before = held({ approved: [{ member: "alice", when: "2026-12-14T02:15:00" }, { member: "carol", when: "2026-12-14T03:15:00" }], can_still_approve: [ME], approvals: "2", complete: false });
        let now: Record<string, unknown> = before;
        world.read = async (method) => (method === "proposal" ? now : []);
        answering(() => (now === before ? "waiting.names.last.answer" : "waiting.names.own-approved.answer"));
        world.functionCall = async (call) => {
            calls.push(call);
            now = held();
        };
        await hooks.awaiting(ME);
        expect(await hooks.approve(31)).toBe(true);
        expect(calls).toEqual([{ service: "auth-multi", plugin: "plugin", intf: "api", method: "approve", params: [31n] }]);
    });
});
