import { describe, expect, it } from "vitest";

import { type Entered, afterRemoval, appSession, barOf, billedWords, entered, inUse, levelOf, pathWords, returnedTo, roleAsk, roleRowWords, settingsSlot } from "./roles-core";
import { roles } from "./roles-hooks";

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

describe("a send in a role, by what the account's service says it becomes", () => {
    it("View: refused, one line, only Close", () => {
        const ask = roleAsk([news], { outcome: "refused", approvalsNeededAfter: 1, canApprove: ["dan"] }, 1, name);
        expect(ask).toMatchObject({ title: "You can view psibase-news but not act for it", line: "Nothing was sent.", press: undefined, answer: "refused" });
    });
    it("Propose: a proposal, and who must approve", () => {
        const ask = roleAsk([family], { outcome: "propose", approvalsNeededAfter: 1, canApprove: ["mom", "dad"] }, 1, name);
        expect(ask).toMatchObject({ title: "Propose for Family", press: "Propose", answer: "proposed", twoStep: undefined });
        expect(ask.line).toBe("mom or dad must approve. 1 approval is needed.");
    });
    it("Approve, more needed: a proposal with the person's approval, counted in the title", () => {
        const ask = roleAsk([acme], { outcome: "propose-and-approve", approvalsNeededAfter: 1, canApprove: ["bob", "carol"] }, 2, name);
        expect(ask).toMatchObject({ title: "Propose for Acme Treasury — 1 of 2 after you", press: "Propose and approve", answer: "proposed" });
    });
    it("Approve, and theirs completes it: two sends, said as two steps", () => {
        const club: Entered = { account: "book-club", name: "Book Club", level: "approve" };
        const ask = roleAsk([club], { outcome: "approve-and-send", approvalsNeededAfter: 0, canApprove: ["erin", "frank"] }, 1, name);
        expect(ask).toMatchObject({ title: "Send as Book Club", press: "Approve and send", answer: "sent", twoStep: ["Your approval", "Sent as Book Club"] });
    });
    it("nested: the account that decides, for the account it is sent as", () => {
        const ask = roleAsk([acme, payroll], { outcome: "propose-and-approve", approvalsNeededAfter: 1, canApprove: ["bob", "carol"] }, 2, name);
        expect(ask.title).toBe("Propose for Acme Treasury, for Payroll — 1 of 2 after you");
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
        expect((await roles.rolesOf("acme-treasury")).map((r) => `${r.account}:${r.owned}:${r.via}`)).toEqual(["payroll:true:acme-treasury", "www.acme:true:acme-treasury"]);
        expect((await roles.sendOutcome("psibase-news", "alice")).outcome).toBe("refused");
        expect((await roles.sendOutcome("family", "alice")).outcome).toBe("propose");
        expect((await roles.sendOutcome("acme-treasury", "alice")).outcome).toBe("propose-and-approve");
        expect((await roles.sendOutcome("book-club", "alice")).outcome).toBe("approve-and-send");
    });
});
