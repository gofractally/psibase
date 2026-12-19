// THE SHARED ACCOUNT'S HOOKS MODULE (../../site/hooks.js), where it carries what an action would do from the
// service's plugin to the page: whole, and never with words of its own. (The decoding itself is the plugin's:
// ../../plugin/tests/logic.rs.)
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeEach, describe, expect, it } from "vitest";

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
