// WHICH FAILURE IS THE CHAIN'S REFUSAL FOR WANT OF RESOURCES (refused.ts), and what is said of it. The sentences are
// the ones a node gave (seen on a page before this: "chain: <account> has insufficient resource balance").
import { expect, it } from "vitest";

import { networkSaid, notEnough, wantOfResources } from "./refused";

it("the chain's refusal for want of resources is known by its kind and its words, and its own sentence is handed back", () => {
    expect(wantOfResources(new Error("chain: pamqqv60 has insufficient resource balance"))).toBe("pamqqv60 has insufficient resource balance");
    // (Not an Error: the text itself.)
    expect(wantOfResources("chain: a.b-c1 has insufficient resource balance")).toBe("a.b-c1 has insufficient resource balance");
});

it("another refusal of the chain is not taken for it", () => {
    expect(wantOfResources(new Error("chain: that file is not a picture"))).toBeUndefined();
    expect(wantOfResources(new Error("chain: insufficient balance"))).toBeUndefined();
});

it("the same words in a failure that is not the chain's are not taken for it", () => {
    expect(wantOfResources(new Error("alice has insufficient resource balance"))).toBeUndefined();
    expect(wantOfResources(new Error("declined: alice has insufficient resource balance"))).toBeUndefined();
    expect(wantOfResources(new Error("proposed: chain: alice has insufficient resource balance"))).toBeUndefined();
    expect(wantOfResources(undefined)).toBeUndefined();
});

it("the person is told in plain words; the network's own sentence is said as the network's", () => {
    expect(notEnough("this picture")).toBe("Not saved: your account does not have enough resources for this picture yet.");
    expect(networkSaid("alice has insufficient resource balance")).toBe("The network said: alice has insufficient resource balance");
});
