// What the page makes of the plugin's `open` (./keys.ts): one call, one of the states, never a rejection.
import { describe, expect, it } from "vitest";

import { openChat } from "@/keys";
import { grantOf } from "@/lib/needs-user";
import type { KeysState, Status } from "@/plugin";

const status = (keys: KeysState, user = "alice"): Status => ({ user, keys, key_version: keys === "ready" ? 1 : 0, device: "", introducer: "none", pending: 0 });
const plugin = (answer: () => Status | Promise<Status>) => {
    const calls: string[] = [];
    return { calls, call: (async (method: string) => (calls.push(method), answer())) as never };
};

describe("openChat", () => {
    it("asks the plugin to open, once, and nothing else: no key is made, read, saved or published by the page", async () => {
        const p = plugin(() => status("ready"));
        expect(await openChat(p)).toEqual({ kind: "ready" });
        expect(p.calls).toEqual(["open"]);
    });
    it("names each thing that stands in the way as the plugin said it", async () => {
        for (const keys of ["pending", "locked", "other-passkey", "apart"] as const) expect(await openChat(plugin(() => status(keys)))).toEqual({ kind: keys });
    });
    it("is signed out where the plugin has no user", async () => {
        expect(await openChat(plugin(() => status("", "")))).toEqual({ kind: "signed-out" });
    });
    it("takes no state it does not know for open: an answer without one, or with a word of another build, is an error", async () => {
        expect((await openChat(plugin(() => status("")))).kind).toBe("error");
        expect((await openChat(plugin(() => status("unlocked" as KeysState)))).kind).toBe("error");
    });
    it("never rejects: what the plugin refuses is said, with its words", async () => {
        const refused = await openChat(plugin(() => Promise.reject(new Error("host: the page that asked for this is gone"))));
        expect(refused.kind).toBe("error");
        expect(refused).toMatchObject({ text: expect.stringContaining("the page that asked for this is gone") });
    });
});

describe("another app's question (lib/needs-user.ts)", () => {
    it("is read from a refusal that names where the person answers: the app's sentence, and the hop", () => {
        const error = Object.assign(new Error("needs-user: contacts 7: Chat wants to look up names in your contacts"), { needs: { app: "contacts", hop: "h1" } });
        expect(grantOf(error)).toEqual({ sentence: "Chat wants to look up names in your contacts", hop: "h1" });
    });
    it("in the dock has no hop: the question was shown over the page and put off", () => {
        expect(grantOf(new Error("needs-user: contacts 7: Chat wants to look up names"))).toEqual({ sentence: "Chat wants to look up names", hop: "" });
    });
    it("is not read into any other refusal", () => {
        expect(grantOf(new Error("declined: not now"))).toBeUndefined();
        expect(grantOf(null)).toBeUndefined();
        expect(grantOf({ message: 7 })).toBeUndefined();
    });
});
