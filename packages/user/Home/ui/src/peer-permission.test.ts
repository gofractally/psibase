import { describe, expect, it, vi } from "vitest";
import { peerPermission } from "./peer-permission";
import { defaults, type Decision, type Privacy } from "./peer-privacy";

function fixture() {
    const state = { user: "alice", front: true, present: true, defer: false, notices: [] as string[][], apps: ["mail", "chat"], asked: 0, settings: 0, decision: "allowed" as Decision, ads: [] as string[][], flushes: [] as string[][] };
    const ledger = new Map<string, Privacy>();
    const control = peerPermission({
        user: () => state.user,
        apps: () => state.apps,
        present: () => state.present,
        front: () => state.front,
        hidden: () => state.present && !state.front,
        mention: ({ app, authors, count }) => state.notices.push([app, ...authors, String(count)]),
        contact: async who => who === "bob",
        ask: async () => { state.asked++; return state.decision; },
        settings: () => { state.settings++; },
        changed() {}, reset() {},
        refresh: (_as, granted) => state.ads.push(granted),
        flush: (user, app) => state.flushes.push([user, app]),
        connect(chain, user, changed) {
            const key = chain + "/" + user;
            const rules = ledger.get(key) ?? defaults();
            ledger.set(key, rules);
            queueMicrotask(() => changed(rules));
            return { close() {}, refresh() {}, edit: async (change) => { if (state.defer) await Promise.resolve(); change(rules); changed(rules); } };
        },
    });
    const send = (op: string, fields: object = {}, app = "mail") => new Promise<object>((resolve) =>
        control.message({ app, id: 1 }, { dock: 1, type: "background-access", id: 3, op, reason: "Get updates", ...fields }, resolve));
    return { state, control, send };
}

describe("background permission", () => {
    it("binds each request to the actual foreground frame, user, chain and installed app", async () => {
        const { state, control, send } = fixture();
        control.change("test-1");
        await Promise.resolve();
        state.front = false;
        expect(await send("request")).toMatchObject({ status: "unavailable" });
        state.front = true;
        expect(await send("request", { app: "chat" })).toMatchObject({ status: "allowed" });
        expect(control.approved()).toEqual(["mail"]);
        expect(await send("request", {}, "gone")).toMatchObject({ status: "unavailable" });
        state.apps = ["chat"];
        control.advertise();
        expect(state.ads.at(-1)).toEqual([]);
        state.apps.push("mail");
        control.change("test-2");
        await Promise.resolve();
        expect(control.approved()).toEqual([]);
        state.user = "bob";
        control.change("test-1");
        await Promise.resolve();
        expect(control.approved()).toEqual([]);
        state.user = "alice";
        control.change("test-1");
        await Promise.resolve();
        expect(control.approved()).toEqual(["mail"]);
        control.pause(true);
        expect(control.approved()).toEqual([]);
        expect((await control.permission("mail", "bob")).receive).toBe(false);
    });
    it("resubmits only active approvals after a network reconnect or a repeated chain announcement", async () => {
        const { state, control, send } = fixture();
        control.change("test");
        await Promise.resolve();
        expect(await send("request")).toMatchObject({ status: "allowed" });
        state.decision = "denied";
        await send("request", {}, "chat");
        const start = state.ads.length;
        control.change("test");
        control.change("test");
        expect(state.ads.slice(start)).toEqual([["mail"], ["mail"]]);
        state.apps = [];
        control.change("test");
        expect(state.ads.at(-1)).toEqual([]);
        state.user = "bob";
        control.change("test");
        expect(control.approved()).toEqual([]);
        await Promise.resolve();
        expect(state.ads.at(-1)).toEqual([]);
    });
    it("suppresses future denied prompts, allows a settings visit and gates queue flush and receipts", async () => {
        const { state, control, send } = fixture();
        control.change("test");
        await Promise.resolve();
        state.decision = "denied";
        expect(control.legacyWake("mail")).toBe(true);
        expect(await send("request")).toMatchObject({ status: "denied" });
        const before = state.ads.length;
        expect(await send("request")).toMatchObject({ status: "denied" });
        await send("flush");
        expect(state.asked).toBe(1);
        expect(state.flushes).toEqual([]);
        expect((await control.permission("mail", "bob")).receive).toBe(false);
        expect(control.legacyWake("mail")).toBe(false);
        expect(state.ads).toHaveLength(before);
        await send("settings");
        expect(state.settings).toBe(1);
        await control.edit(p => {
            p.apps.get("mail")!.decision = "allowed";
            p.receipts = "contacts";
        });
        expect(await send("status", { account: "bob" })).toMatchObject({ receipts: true });
        expect(await send("status", { account: "carol" })).toMatchObject({ receipts: false });
        await send("flush", {app: "chat"});
        expect(state.ads).toHaveLength(before + 1);
        expect(state.flushes).toEqual([["alice", "mail"]]);
        expect(control.legacyWake("mail")).toBe(false);
        expect(control.legacyWake("chat")).toBe(true);
        expect((await control.permission("chat", "bob")).receive).toBe(false);
        expect((await control.permission("mail", "bob")).receive).toBe(true);
        await control.edit(p => p.people.set("bob", { blocked: true }));
        expect(await send("status", { account: "bob" })).toMatchObject({ receipts: false });
    });
    it("cancels when the asking page disappears", async () => {
        const { control, send } = fixture();
        control.change("test");
        await Promise.resolve();
        const prompt = send("request");
        control.gone(1);
        expect(await prompt).toMatchObject({ status: "unavailable" });
        expect(control.approved()).toEqual([]);
    });
});

describe("foreground peer fetch", () => {
    it("requires the right frame, app, audience and CID plus a live approval when the reply arrives", async () => {
        const { control, send, state } = fixture();
        const frame = { id: 1, app: "mail" };
        const cid = Uint8Array.from([1, 85, 18, 32, ...new Uint8Array(32)]);
        const data = new Uint8Array([1]);
        const called: string[] = [];
        const read = async (who: string, app: string, from: string) => {
            called.push([who, app, from].join("/"));
            return data;
        };
        control.change("test");
        await Promise.resolve();
        expect(await control.fetch(frame, "bob", cid, read)).toBeUndefined();
        await send("request");
        expect(await control.fetch(frame, "carol", cid, read)).toBeUndefined();
        expect(await control.fetch(frame, "bob", cid.slice(1), read)).toBeUndefined();
        expect(await control.fetch({ ...frame, app: "chat" }, "bob", cid, read)).toBeUndefined();
        state.front = false;
        expect(await control.fetch(frame, "bob", cid, read)).toBeUndefined();
        state.front = true;
        expect(called).toEqual([]);
        expect(await control.fetch(frame, "bob", cid, read)).toEqual(data);
        expect(await control.fetch(frame, "alice", cid, read)).toEqual(data);
        expect(called).toEqual(["alice/mail/bob", "alice/mail/alice"]);
        expect(await control.fetch(frame, "bob", cid, async () => {
            await control.edit(p => p.people.set("bob", { blocked: true }));
            return data;
        })).toBeUndefined();
        expect(await control.fetch(frame, "alice", cid, async () => {
            control.clear();
            return data;
        })).toBeUndefined();
    });
});

describe("live listener permissions", () => {
    it("gates live traffic by the same contact rules without granting closed-page access", async () => {
        const { control, state } = fixture();
        control.change("dev");
        await Promise.resolve();
        let listening = true;
        const live = (who: string) => control.permission("chat", who, () => listening);
        expect((await control.permission("chat", "bob")).receive).toBe(false);
        expect(await live("bob")).toEqual({receive:true,contact:true,presence:"online",notify:true,receipts:false});
        expect((await live("carol")).receive).toBe(false);
        await control.edit(p => {
            p.away = true;
            p.quiet = true;
            p.people.set("bob",{blocked:false, receipts:true});
        });
        expect(await live("bob")).toEqual({receive:true,contact:true,presence:"away",notify:false,receipts:true});
        await control.edit(p => {p.receive="everyone";});
        expect(await live("carol")).toMatchObject({receive:true,contact:false,receipts:false,presence:"hidden"});
        const check = live("bob");
        listening = false;
        expect((await check).receive).toBe(false);
        listening = true;
        await control.edit(p => p.people.set("bob",{blocked:true,receipts:true,receive:true}));
        expect((await live("bob")).receive).toBe(false);
        state.apps = [];
        expect((await live("bob")).receive).toBe(false);
        expect(control.approved()).toEqual([]);
    });
});

describe("approved background pages", () => {
    const open = async () => {
        const held = fixture();
        held.control.change("test");
        await Promise.resolve();
        return held;
    };
    it("requires fresh consent to keep a page running after a plugin-only approval", async () => {
        const { control, state, send } = await open();
        expect(await send("request", { retain: "yes" })).toMatchObject({ status: "unavailable", retained: false });
        expect(await send("request")).toMatchObject({ status: "allowed", retained: false });
        state.front = false;
        expect(await send("request", { retain: true })).toMatchObject({ status: "unavailable", retained: false });
        state.front = true;
        state.decision = "denied";
        expect(await send("request", { retain: true })).toMatchObject({ status: "denied", retained: false });
        expect(control.stateOf("mail")).toEqual({ status: "allowed", retained: false });
        await send("release");
        await send("request", { retain: true });
        expect(state.asked).toBe(2);
        expect(control.approved()).toEqual(["mail"]);
    });
    it("retains only the sender and permits a hidden release without revoking plugin access", async () => {
        const { control, state, send } = await open();
        expect(await send("request", { app: "chat", retain: true })).toMatchObject({ status: "allowed", retained: true });
        expect(control.stateOf("chat")).toEqual({ status: "ask", retained: false });
        state.front = false;
        await send("release", { app: "mail" }, "chat");
        expect(await send("status")).toMatchObject({ status: "allowed", retained: true });
        expect(await send("release")).toMatchObject({ status: "allowed", retained: false });
        expect(control.approved()).toEqual(["mail"]);
        state.front = true;
        expect(await send("request", { retain: true })).toMatchObject({ status: "allowed", retained: true });
        expect(state.asked).toBe(2);
        control.pause(true);
        expect(control.stateOf("mail")).toEqual({ status: "unavailable", retained: false });
    });
    it("discards a pending release when the originating page was replaced", async () => {
        const { control, state, send } = await open();
        await send("request", { retain: true });
        state.front = false;
        state.defer = true;
        const stale = send("release");
        state.present = false;
        expect(await stale).toMatchObject({ status: "unavailable" });
        expect(control.stateOf("mail").retained).toBe(true);
    });
    it("notifies only about allowed accounts in a hidden, present app without reporting delivery", async () => {
        const { control, state, send } = await open();
        const notify = async (account = "bob") => {
            const ack = await send("mention", { group: new Uint8Array(16), account, app: "chat", message: "private text" });
            await Promise.resolve();
            return ack;
        };
        await send("request", { retain: true });
        const ack = await notify();
        state.front = false;
        expect(await notify("carol")).toEqual(ack);
        expect(await notify("alice")).toEqual(ack);
        expect(await notify("bogus/name")).toEqual(ack);
        await control.edit(p => p.people.set("bob", { blocked: true, notify: true }));
        expect(await notify()).toEqual(ack);
        await control.edit(p => p.people.set("bob", { blocked: false, notify: false }));
        await notify();
        await control.edit(p => { p.people.delete("bob"); p.quiet = true; });
        await notify();
        await control.edit(p => { p.quiet = false; p.apps.get("mail")!.notify = false; });
        await notify();
        await control.edit(p => { p.apps.get("mail")!.notify = true; });
        state.present = false;
        await notify();
        expect(state.notices).toEqual([]);
        state.present = true;
        vi.useFakeTimers();
        try {
            expect(await notify()).toEqual(ack);
            await notify();
            await vi.advanceTimersByTimeAsync(250);
            expect(state.notices).toEqual([["mail", "bob", "2"]]);
            await control.edit(p => { p.quiet = true; });
            expect(state.notices.at(-1)).toEqual(["mail", "0"]);
        } finally {
            vi.useRealTimers();
        }
    });
    it("cancels pending contacts on read and removes active notices when the sender ceases to be a contact", async () => {
        const { control, state, send } = await open();
        await send("request", { retain: true });
        state.front = false;
        const group = new Uint8Array(16);
        vi.useFakeTimers();
        try {
            await Promise.all([send("mention", { account: "bob", group }), send("mention-clear", { group: group.slice() })]);
            await send("mention", { account: "bob", group: "invalid" });
            await vi.advanceTimersByTimeAsync(250);
            expect(state.notices).toEqual([]);
            await send("mention", { account: "bob", group });
            await vi.advanceTimersByTimeAsync(250);
            expect(state.notices).toEqual([["mail", "bob", "1"]]);
            control.contactChanged("bob");
            expect(state.notices.at(-1)).toEqual(["mail", "0"]);
        } finally {
            vi.useRealTimers();
        }
    });
    it("never announces from an old session or an unretained page", async () => {
        const { state, control, send } = await open();
        await send("request");
        state.front = false;
        await send("mention", { group: new Uint8Array(16), account: "bob" });
        await Promise.resolve();
        state.front = true;
        await send("request", { retain: true });
        state.front = false;
        const pending = send("mention", { group: new Uint8Array(16), account: "bob" });
        control.clear();
        await pending;
        await Promise.resolve();
        expect(state.notices).toEqual([]);
    });
});
