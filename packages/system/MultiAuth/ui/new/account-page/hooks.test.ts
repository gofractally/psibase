// THE SHARED ACCOUNT'S HOOKS MODULE (../../site/hooks.js):
// - where it carries what an action would do from the service's plugin to the page: whole, and never with words of
//   its own (the decoding itself is the plugin's: ../../plugin/tests/logic.rs);
// - where it sends: the approval that completes a proposal goes WITH ITS SEND as one call of the plugin (one
//   transaction of the person's), the approval goes alone where the network refuses that at the send, and "Send now"
//   is the send alone. (What the chain does with those transactions: ../../service/src/tests/billing.rs.)
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeEach, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const { hooks } = (await import("../../site/hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => Promise<any>> };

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

describe("the approval that completes a proposal, and the send", () => {
    const ME = "bob";
    /** A proposal as the client plugin gives one to a page (`proposal`). */
    const held = (over: Record<string, unknown> = {}) => ({
        id: "7",
        account: "larimer1",
        on_behalf_of: [],
        points_at: "0",
        proposer: "alice",
        reason: "",
        proposed: "2026-12-14T02:15:00",
        expires: "2026-12-21T02:15:00",
        expired: false,
        control: false,
        approved: [{ member: "alice", when: "2026-12-14T02:15:00" }, { member: "carol", when: "2026-12-14T03:15:00" }],
        rejected: [],
        can_still_approve: [ME],
        approvals_needed: "3",
        approvals: "2",
        complete: false,
        steps: [],
        sent_as: "larimer1",
        actions: [],
        ...over,
    });
    const withMe = (over: Record<string, unknown> = {}) => held({ approved: [...held().approved, { member: ME, when: "2026-12-14T04:15:00" }], can_still_approve: [], approvals: "3", ...over });
    /** The node's refusal of a pushed transaction, as a failed call of the plugin carries it (common-lib refusal.ts). */
    const refusal = (text: string, actionIndex?: number) => Object.assign(new Error(text), { refusal: { cause: "service", trxId: new Uint8Array(32), actionIndex, service: actionIndex === undefined ? undefined : "auth-multi", method: actionIndex === undefined ? undefined : ["approve", "sendpreapproved"][actionIndex], bytes: new Uint8Array(), text } });
    /** The plugin's calls, each answered (or failed) in turn by `answers`; the proposal as the service has it after each call that went through. */
    const sending = async (answers: (Error | null)[], after: (Record<string, unknown> | null)[]) => {
        let now: Record<string, unknown> | null = held();
        world.read = async (method) => (method === "proposal" ? now : []);
        world.functionCall = async (call) => {
            calls.push(call);
            const answer = answers.shift();
            if (answer === undefined) throw new Error(`a call nobody asked for: ${call.method}`);
            if (answer) throw answer;
            now = after.shift() ?? null;
        };
        // (Who the page asked about: the person signed in.)
        await hooks.awaiting(ME);
    };
    const sent = () => calls.map((call) => [call.method, call.params]);

    it("is ONE call of the service's plugin, the approval with the send, and is answered as sent", async () => {
        await sending([null], [null]);
        expect(await hooks.approveAndSend(7)).toStrictEqual({ sent: true, complete: true });
        expect(calls).toEqual([{ service: "auth-multi", plugin: "plugin", intf: "api", method: "approveAndSend", params: [7n] }]);
    });

    it("where the network refuses the two at the send, the approval goes alone, and the send's own refusal is carried when the service says it is complete", async () => {
        const closed = refusal("the matter is closed", 1);
        await sending([closed, null], [withMe({ complete: true })]);
        const became = await hooks.approveAndSend(7);
        expect(sent()).toEqual([["approveAndSend", [7n]], ["approve", [7n]]]);
        expect(became).toStrictEqual({ sent: false, complete: true, why: closed });
    });

    it("where the service says it is not complete after the approval, no refusal is carried: it needs others still", async () => {
        await sending([refusal("proposal is not approved: 2 of 3 approvals", 1), null], [withMe({ approvals: "2", approvals_needed: "3", approved: [{ member: "carol", when: "x" }, { member: ME, when: "y" }] })]);
        const became = await hooks.approveAndSend(7);
        expect(sent()).toEqual([["approveAndSend", [7n]], ["approve", [7n]]]);
        expect(became).toStrictEqual({ sent: false, complete: false });
    });

    it("a refusal that names no action (the transaction itself: its cost) is tried as the approval alone as well", async () => {
        const broke = refusal(`${ME} has insufficient resource balance`);
        await sending([broke, null], [withMe({ complete: true })]);
        expect(await hooks.approveAndSend(7)).toStrictEqual({ sent: false, complete: true, why: broke });
        expect(sent().map(([method]) => method)).toEqual(["approveAndSend", "approve"]);
    });

    it("sends nothing more after what is not the network's refusal of the send: the person said no, no answer came, the approval itself was refused", async () => {
        for (const failure of [new Error("declined: you did not approve the transaction"), new Error("unknown-outcome: no reply came"), refusal("already approved", 0)]) {
            calls = [];
            await sending([failure], []);
            await expect(hooks.approveAndSend(7), failure.message).rejects.toBe(failure);
            expect(sent(), failure.message).toEqual([["approveAndSend", [7n]]]);
        }
    });

    it("an approval that is refused alone too is not approved: its own refusal is what is thrown", async () => {
        const expired = refusal("proposal expired", 0);
        await sending([refusal("proposal expired", 1), expired], []);
        await expect(hooks.approveAndSend(7)).rejects.toBe(expired);
        expect(sent().map(([method]) => method)).toEqual(["approveAndSend", "approve"]);
    });

    // LONG NAMES (gofractally/psibase#2608): the host names the person; the service says a member as the text of
    // the account's number, which is no name where the name does not fit the number (`#` and 13 characters). Whose
    // approval it is is told by the ACCOUNT (the client plugin's `names`), never by the letters.
    it("a person the service says as the text of a number is seen to have approved at once, where the send was refused and the approval went alone", async () => {
        const [NAMED, NUMBERED] = ["tkpklnzl", "#nocuqinptieqa"];
        vi.useFakeTimers();
        try {
            let now: Record<string, unknown> | null = held({ can_still_approve: [NUMBERED] });
            let readings = 0;
            world.read = async (method, args) => {
                if (method === "names") return (args.accounts as string[]).map((account) => (account === NUMBERED ? NAMED : account));
                if (method !== "proposal") return [];
                readings++;
                return now;
            };
            const closed = refusal("the account is closed to sends", 1);
            const answers: (Error | null)[] = [closed, null];
            world.functionCall = async (call) => {
                calls.push(call);
                const answer = answers.shift();
                if (answer) throw answer;
                now = held({ approved: [...held().approved, { member: NUMBERED, when: "2026-12-14T04:15:00" }], can_still_approve: [], approvals: "3", complete: true });
            };
            await hooks.awaiting(NAMED);
            const began = Date.now();
            const doing = hooks.approveAndSend(7).then(
                (value) => ({ value }),
                (error: Error) => ({ error }),
            );
            // (Every wait of the module runs out: what is counted is how long it waited, and how often it read.)
            await vi.runAllTimersAsync();
            expect(await doing).toStrictEqual({ value: { sent: false, complete: true, why: closed } });
            expect(sent().map(([method]) => method)).toEqual(["approveAndSend", "approve"]);
            expect([readings, Date.now() - began]).toEqual([1, 0]);
        } finally {
            vi.useRealTimers();
        }
    });

    it("\"Send now\" is one call, the send alone, with the proposal's number and nothing else", async () => {
        await sending([null], [null]);
        await hooks.sendPreApproved(7);
        expect(calls).toEqual([{ service: "auth-multi", plugin: "plugin", intf: "api", method: "sendPreApproved", params: [7n] }]);
    });
});
