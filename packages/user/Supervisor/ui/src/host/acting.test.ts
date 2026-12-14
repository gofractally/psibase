import { describe, expect, it } from "vitest";

import { actingOf, hostKey, mayBeTold, toldAs, whereItGoes } from "./acting";

const acting = actingOf("alice", ["larimerllc"], ["auth-sig", "auth-multi"])!;
const deep = actingOf("alice", ["larimerllc", "tradeunion"], ["auth-sig", "auth-multi", "union-vote"])!;
const carried = (app: string) => ({ app, shell: "home" });

describe("who an app's plugin is told it runs as, while a role is in use", () => {
    it("an app the dock shows is told the role account, never the person", () => {
        // THE FAULT THIS HOLDS: an app plugin told the person while a role is in use.
        expect(toldAs(acting, "alice", carried("tokens"))).toBe("larimerllc");
    });
    it("no role in use: told the account it is entered as", () => {
        expect(toldAs(undefined, "alice", carried("tokens"))).toBeUndefined();
    });
    it("the auth services of the accounts on the stack learn the person", () => {
        expect(toldAs(acting, "alice", carried("auth-multi"))).toBeUndefined();
        expect(toldAs(acting, "alice", carried("auth-sig"))).toBeUndefined();
    });
    it("the auth service of another account (on no account of the stack) is an app like any other: told the role, not the person", () => {
        // THE FAULT THIS HOLDS: an auth plugin of another account told the person.
        expect(toldAs(acting, "alice", carried("union-vote"))).toBe("larimerllc");
    });
    it("the dock's own plugin, the terminal page and a page outside the dock are told the person", () => {
        expect(toldAs(acting, "alice", { app: "home" })).toBeUndefined();
        expect(toldAs(acting, "alice", carried("home"))).toBeUndefined();
        expect(toldAs(acting, "alice", { app: "tokens", shell: "home", terminal: true })).toBeUndefined();
        expect(toldAs(acting, "alice", { app: "tokens" })).toBeUndefined();
        expect(toldAs(acting, "alice", { app: "tokens", shell: "x-term" })).toBeUndefined();
    });
    it("a role said for another person than the one the page is entered as tells nothing", () => {
        expect(toldAs(acting, "bob", carried("tokens"))).toBeUndefined();
        expect(toldAs(acting, "", carried("tokens"))).toBeUndefined();
    });
    it("the auth service of a deeper rung is told the rung directly below it, never the person", () => {
        // alice > larimerllc > tradeunion. THE FAULT THIS HOLDS: the union's page is told the person.
        expect(toldAs(deep, "alice", carried("union-vote"))).toBe("larimerllc");
        // (The first account's own service is told the person; an ordinary app the account in use.)
        expect(toldAs(deep, "alice", carried("auth-multi"))).toBeUndefined();
        expect(toldAs(deep, "alice", carried("tokens"))).toBe("tradeunion");
    });
    it("a service that is the own one of several rungs: the deepest counts", () => {
        const twice = actingOf("alice", ["llc-one", "llc-two"], ["auth-sig", "auth-multi", "auth-multi"])!;
        expect(toldAs(twice, "alice", carried("auth-multi"))).toBe("llc-one");
    });
    it("a stack and its services are read strictly", () => {
        expect(actingOf("alice", ["alice"], ["auth-sig", "auth-sig"])).toBeUndefined();
        expect(actingOf("alice", ["Not A Name"], ["auth-sig", "auth-multi"])).toBeUndefined();
        expect(actingOf("alice", ["larimerllc"], ["auth-sig"])).toBeUndefined();
        expect(actingOf("alice", ["larimerllc"], ["auth-sig", 7])).toBeUndefined();
        expect(actingOf("alice", [], ["auth-sig"])).toBeUndefined();
        expect(actingOf("alice", undefined, [])).toBeUndefined();
    });
    it("a host for a role is another host than the person's", () => {
        expect(hostKey("alice", undefined)).toBe("alice");
        expect(hostKey("alice", "larimerllc")).not.toBe(hostKey("alice", undefined));
        expect(hostKey("alice", "larimerllc")).not.toBe(hostKey("larimerllc", undefined));
    });
    it("the level bound: told only with at least View at every step of the stack", () => {
        expect(mayBeTold(["approve"])).toBe(true);
        expect(mayBeTold(["view", "propose"])).toBe(true);
        // THE FAULT THIS HOLDS: a role told to an app although its auth service says the person has no level there.
        expect(mayBeTold(["none"])).toBe(false);
        expect(mayBeTold(["approve", "none"])).toBe(false);
        expect(mayBeTold([undefined])).toBe(false);
        expect(mayBeTold([])).toBe(false);
    });
    it("what a plugin made as a role goes to the dock's unwinding or nowhere: never to the person's key", () => {
        expect(whereItGoes(false, false)).toBe("sign");
        expect(whereItGoes(false, undefined)).toBe("sign");
        expect(whereItGoes(true, true)).toBe("dock");
        // THE FAULT THIS HOLDS: a transaction a plugin made as the role, signed with the person's key.
        expect(whereItGoes(true, false)).toBe("nothing");
        expect(whereItGoes(true, undefined)).toBe("nothing");
        // (A page from before the role was entered: its plugin named the person; the dock would send it as the role.)
        expect(whereItGoes(false, true)).toBe("nothing");
    });
});
