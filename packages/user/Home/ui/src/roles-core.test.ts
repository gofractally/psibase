import { describe, expect, it } from "vitest";

import { type Entered, MAX_PATH, afterRemoval, appSession, barOf, billedWords, entered, inUse, levelOf, pathWords, planOf, relayed, returnedTo, roleAsk, roleRowWords, sameActions, settingsSlot } from "./roles-core";
import { type Action, roles } from "./roles-hooks";

const acme: Entered = { account: "acme-treasury", name: "Acme Treasury", level: "approve" };
const payroll: Entered = { account: "payroll", name: "Payroll", level: "approve", ownedBy: "acme-treasury" };
const family: Entered = { account: "family", name: "Family", level: "propose" };
const news: Entered = { account: "psibase-news", name: "psibase-news", level: "view" };
const name = (account: string) => roles.nameOf(account);

describe("the path of roles", () => {
    it("the account in use is the deepest role, or the person", () => {
        expect(inUse("alice", [])).toBe("alice");
        expect(inUse("alice", [acme, payroll])).toBe("payroll");
    });
    it("the level is the lowest along the path", () => {
        expect(levelOf([])).toBe("approve");
        expect(levelOf([acme, payroll])).toBe("approve");
        expect(levelOf([family, payroll])).toBe("propose");
        expect(levelOf([acme, news])).toBe("view");
    });
    it("a step that gives no level is not taken, nor one back onto the path", () => {
        expect(entered("alice", [], { ...acme, level: "none" })).toEqual([]);
        expect(entered("alice", [acme], acme)).toEqual([acme]);
        expect(entered("alice", [acme], { ...acme, account: "alice" })).toEqual([acme]);
        expect(entered("alice", [acme], payroll)).toEqual([acme, payroll]);
    });
    it("returning to the person leaves every role; to a role, those under it; to anything else, nothing", () => {
        expect(returnedTo("alice", [acme, payroll], "alice")).toEqual([]);
        expect(returnedTo("alice", [acme, payroll], "acme-treasury")).toEqual([acme]);
        expect(returnedTo("alice", [acme, payroll], "bob")).toEqual([acme, payroll]);
    });
});

describe("a member change that removes somebody", () => {
    it("the person taken out of a role they entered leaves it and all under it", () => {
        expect(afterRemoval("alice", [acme, payroll], { account: "acme-treasury", removed: ["alice"] })).toEqual([]);
    });
    it("the account one step up taken out of a deeper one leaves from there", () => {
        expect(afterRemoval("alice", [acme, payroll], { account: "payroll", removed: ["acme-treasury"] })).toEqual([acme]);
    });
    it("somebody else removed, or another account's change, changes nothing", () => {
        expect(afterRemoval("alice", [acme], { account: "acme-treasury", removed: ["bob"] })).toEqual([acme]);
        expect(afterRemoval("alice", [acme], { account: "family", removed: ["alice"] })).toEqual([acme]);
        expect(afterRemoval("alice", [acme, payroll], { account: "payroll", removed: ["alice"] })).toEqual([acme, payroll]);
    });
});

describe("what a framed app is told", () => {
    it("in a role: the role account and the level, and nothing of the person or the path", () => {
        const said = appSession("alice", [acme, payroll]);
        expect(said).toEqual({ account: "payroll", level: "approve" });
        expect(JSON.stringify(said)).not.toContain("alice");
        expect(JSON.stringify(appSession("alice", [news]))).not.toContain("alice");
        expect(appSession("alice", [news])).toEqual({ account: "psibase-news", level: "view" });
    });
    it("with no role: the person's own account and no level; nobody: nobody", () => {
        expect(appSession("alice", [])).toEqual({ account: "alice" });
        expect(appSession(null, [acme])).toEqual({ account: null });
    });
});

describe("the bar's account button", () => {
    it("is the account's own with no role", () => {
        expect(barOf("alice", [])).toBeUndefined();
    });
    it("in a role says the path, the level and the depth, whatever the depth", () => {
        for (const path of [[acme], [acme, payroll], [family], [news]]) {
            const bar = barOf("alice", path)!;
            expect(bar).toBeDefined();
            expect(bar.deepest).toBe(path[path.length - 1].name);
            expect(bar.depth).toBe(path.length);
            expect(bar.chip).toBe({ approve: "Approve", propose: "Propose", view: "View" }[levelOf(path) as "approve"]);
            expect(bar.crumbs[0]).toEqual({ account: "alice", label: "alice", person: true, last: false });
            expect(bar.crumbs[bar.crumbs.length - 1]).toMatchObject({ account: path[path.length - 1].account, last: true });
            expect(bar.label).toContain(path[path.length - 1].name);
        }
    });
    it("collapses the middle of a long path and keeps the person and the last two", () => {
        const deep: Entered = { account: "desk", name: "Desk", level: "approve" };
        const bar = barOf("alice", [acme, payroll, deep])!;
        expect(bar.crumbs.map((c) => ("gap" in c ? "…" : c.label))).toEqual(["alice", "…", "Payroll", "Desk"]);
        expect(bar.depth).toBe(3);
    });
    it("the full path, as the approval window says it", () => {
        expect(pathWords("alice", [acme, payroll])).toBe("alice, for Acme Treasury, for Payroll");
        expect(pathWords("alice", [])).toBe("alice");
    });
});

describe("the Roles section and who pays", () => {
    it("a row says how the account is reached, the level and what waits", () => {
        expect(roleRowWords({ name: "Acme Treasury", level: "approve", public: false, owned: false }, "", 2)).toEqual({ name: "Acme Treasury", small: "Lists you", level: "Approve", waits: "2 waiting" });
        expect(roleRowWords({ name: "Payroll", level: "approve", public: false, owned: true, via: "acme-treasury" }, "Acme Treasury", 0)).toEqual({ name: "Payroll", small: "Owned by Acme Treasury", level: "Approve", waits: "" });
        expect(roleRowWords({ name: "psibase-news", level: "view", public: true, owned: false }, "", 0).small).toBe("Public");
    });
    it("network use is charged to the person", () => {
        expect(billedWords("alice")).toBe("Network use is charged to @alice.");
    });
});

const union: Entered = { account: "dockers-union", name: "Dockers Union", level: "approve" };
const pay: Action = { sender: "", service: "wallet", method: "pay", data: { to: "printer", amount: 500 } };

describe("the relay of a send in a role: each account's own auth plugin wraps, outermost first", () => {
    it("no role: the person's service answers the actions unchanged, and they are what is signed", async () => {
        expect(await relayed("alice", [], [pay], roles.wrap)).toEqual([pay]);
    });
    it("two layers of two different services: a proposal to open a motion, sent by the person", async () => {
        const acts = await relayed("alice", [acme, union], [{ ...pay, sender: "dockers-union" }], roles.wrap);
        expect(acts).toHaveLength(1);
        // The person's one action is the shared account's, and its sender is the person.
        expect(acts![0]).toMatchObject({ sender: "alice", service: "auth-roles" });
        // Inside it (the dummy's own packing, read here only to check the order): the union's action, sent by the seat.
        const inside = (acts![0].data as { account: string; actions: Action[] }).actions[0];
        expect(inside).toMatchObject({ sender: "acme-treasury", service: "union-vote" });
        expect((inside.data as { actions: Action[] }).actions[0]).toMatchObject({ sender: "dockers-union", service: "wallet", method: "pay" });
    });
    it("each account on the path is asked once, the account in use first, the person last", async () => {
        const asked: string[] = [];
        await relayed("alice", [acme, union], [pay], (account, actions) => (asked.push(account), roles.wrap(account, actions)));
        expect(asked).toEqual(["dockers-union", "acme-treasury", "alice"]);
    });
    it("a person whose own service does not answer the actions unchanged signs nothing", async () => {
        expect(await relayed("alice", [acme], [pay], (account, actions) => (account === "alice" ? Promise.resolve([{ ...actions[0], method: "other" }]) : roles.wrap(account, actions)))).toBeUndefined();
    });
    it("a path deeper than the dock's bound is not walked, and none deeper is entered", async () => {
        const deep = Array.from({ length: MAX_PATH + 1 }, (_, i): Entered => ({ account: `r${i}`, name: `R${i}`, level: "approve" }));
        let asked = 0;
        expect(await relayed("alice", deep, [pay], (_a, actions) => (asked++, Promise.resolve(actions)))).toBeUndefined();
        expect(asked).toBe(0);
        expect(entered("alice", deep.slice(0, MAX_PATH), deep[MAX_PATH])).toHaveLength(MAX_PATH);
    });
    it("the same actions: service, method and the very argument; the sender is the dock's to write", () => {
        expect(sameActions([pay], [{ ...pay, sender: "bob" }])).toBe(true);
        expect(sameActions([pay], [{ ...pay, data: { ...(pay.data as object) } }])).toBe(false);
        expect(sameActions([pay], [pay, pay])).toBe(false);
    });
});

describe("a send in a role: the plan is the plugins' own nested description, numbered and named by the path", () => {
    const rendered = async (path: Entered[]) => {
        const acts = await relayed("alice", path, [{ ...pay, sender: path[path.length - 1].account }], roles.wrap);
        return Promise.all(acts!.map((a) => roles.render(a)));
    };
    it("View: refused, only Close", async () => {
        const ask = roleAsk("alice", [news], await rendered([news]), { outcome: "refused" }, name);
        expect(ask).toMatchObject({ title: "You can view psibase-news but not act for it", press: undefined, answer: "refused" });
    });
    it("Propose: the one layer's own sentence, and the app's call is answered proposed", async () => {
        const ask = roleAsk("alice", [family], await rendered([family]), { outcome: "propose" }, name);
        expect(ask).toMatchObject({ title: "Propose for Family", press: "Propose", answer: "proposed", twoStep: undefined });
        expect(ask.plan).toEqual([{ number: 1, who: "alice, in Family", account: "family", authService: "auth-roles", sentence: "Propose for Family. mom or dad must approve; 1 approval is needed." }]);
    });
    it("no count of approvals is the dock's own: the title has none, whatever the service's sentence says", async () => {
        const ask = roleAsk("alice", [acme], await rendered([acme]), { outcome: "propose-and-approve" }, name);
        expect(ask).toMatchObject({ title: "Propose for Acme Treasury", press: "Propose and approve", answer: "proposed" });
        expect(ask.title).not.toMatch(/\d/);
    });
    it("theirs completes it: the person's one transaction and the account's send, said as two steps", async () => {
        const club: Entered = { account: "book-club", name: "Book Club", level: "approve" };
        const ask = roleAsk("alice", [club], await rendered([club]), { outcome: "approve-and-send" }, name);
        expect(ask).toMatchObject({ title: "Send as Book Club", press: "Approve and send", answer: "sent", twoStep: ["Your approval", "Sent as Book Club"] });
    });
    it("TWO DIFFERENTLY-RULED LAYERS: one line each, each by its own service, the person's step first", async () => {
        const ask = roleAsk("alice", [acme, union], await rendered([acme, union]), { outcome: "propose-and-approve" }, name);
        expect(ask.plan.map((l) => [l.number, l.who, l.account, l.authService])).toEqual([
            [1, "alice, in Acme Treasury", "acme-treasury", "auth-roles"],
            [2, "Acme Treasury, in Dockers Union", "dockers-union", "union-vote"],
        ]);
        // Each sentence is its service's, as it said it: the shared account counts approvals, the union votes by weight.
        expect(ask.plan[0].sentence).toContain("first of 2");
        expect(ask.plan[1].sentence).toContain("25 of 100 votes");
        expect(ask.title).toBe("Propose for Dockers Union");
        // A layer above the person's decides in its own way: nothing is "sent" by their press.
        expect(roleAsk("alice", [acme, union], await rendered([acme, union]), { outcome: "approve-and-send" }, name)).toMatchObject({ answer: "proposed", twoStep: undefined });
    });
    it("the target app's own description is no line of the plan: it stays that app's page", async () => {
        const all = await rendered([acme]);
        expect(all[0].inner).toEqual([{ service: "wallet", sentence: "", inner: [] }]);
        expect(planOf("alice", [acme], all, name)).toHaveLength(1);
    });
    it("nothing the person can sign: refused in words, with no plan", () => {
        expect(roleAsk("alice", [acme], undefined, { outcome: "propose" }, name)).toMatchObject({ title: "Acme Treasury cannot send this from here", plan: [], press: undefined, answer: "refused" });
    });
});

describe("settings are kept per person, per role account in use", () => {
    it("a role's are beside the person's own and beside every other role's, whatever the path", () => {
        const own = settingsSlot("alice", []);
        expect(own).toBe("alice");
        expect(settingsSlot("alice", [acme])).toBe("alice/roles/acme-treasury");
        expect(settingsSlot("alice", [acme, payroll])).toBe("alice/roles/payroll");
        expect(settingsSlot("alice", [family, payroll])).toBe(settingsSlot("alice", [acme, payroll]));
        expect(new Set([own, settingsSlot("alice", [acme]), settingsSlot("alice", [family]), settingsSlot("bob", [acme])]).size).toBe(4);
    });
});

describe("the dummy hooks tell the story the walk goes by", () => {
    it("the registry lists the person's roles and a role's own, and the send outcomes are the four of the spec", async () => {
        expect((await roles.rolesOf("alice")).map((r) => `${r.account}:${r.level}`)).toEqual(["acme-treasury:approve", "family:propose", "book-club:approve", "psibase-news:view"]);
        expect((await roles.rolesOf("acme-treasury")).map((r) => `${r.account}:${r.owned}:${r.via}`)).toEqual(["payroll:true:acme-treasury", "www.acme:true:acme-treasury", "dockers-union:false:acme-treasury"]);
        expect((await roles.sendOutcome("psibase-news", "alice")).outcome).toBe("refused");
        expect((await roles.sendOutcome("family", "alice")).outcome).toBe("propose");
        expect((await roles.sendOutcome("acme-treasury", "alice")).outcome).toBe("propose-and-approve");
        expect((await roles.sendOutcome("book-club", "alice")).outcome).toBe("approve-and-send");
    });
});
