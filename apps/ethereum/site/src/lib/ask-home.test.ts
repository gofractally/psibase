// HOME'S QUESTION ABOUT HOSTS, BOTH WAYS: a page library that has
// `dock.hosts.allowList`, and one that has not (this tree's, today).
import { describe, expect, it } from "vitest";

import { CANNOT_ASK, askHome } from "./ask-home";

describe("asking Home to allow hosts", () => {
    it("uses the library's question where it has one: the hosts named, asked once, and what the person said for each", async () => {
        const asked: unknown[][] = [];
        const hosts = {
            kept: "this",
            allowList(this: { kept: string }, domains: string[], options: object) {
                asked.push([this.kept, domains, options]);
                return Promise.resolve(domains.map((domain, at) => ({ domain, allowed: at === 0, more: "left out" })));
            },
            // (The older question, for one host, is not this one and is not used.)
            allow: () => Promise.reject(new Error("not this")),
        };
        const ask = askHome(hosts);
        expect(ask).toBeTypeOf("function");
        expect(await ask!(["node.example", "ethereum.rpc.thirdweb.com"])).toEqual([
            { domain: "node.example", allowed: true },
            { domain: "ethereum.rpc.thirdweb.com", allowed: false },
        ]);
        expect(asked).toEqual([["this", ["node.example", "ethereum.rpc.thirdweb.com"], { ask: true }]]);
    });

    it("asks about at most 8 hosts in one question", async () => {
        let asked: string[] = [];
        const ask = askHome({ allowList: (domains: string[]) => Promise.resolve((asked = domains).map((domain) => ({ domain, allowed: true }))) })!;
        const ten = Array.from({ length: 10 }, (_, n) => `node${n}.example`);
        expect((await ask(ten)).length).toBe(8);
        expect(asked).toEqual(ten.slice(0, 8));
    });

    it("takes only answers of that form, and a refusal is the caller's to say", async () => {
        const odd = askHome({ allowList: () => Promise.resolve([{ domain: "a.example", allowed: "yes" }, null, { domain: "b.example", allowed: false }]) })!;
        expect(await odd(["a.example", "b.example"])).toEqual([{ domain: "b.example", allowed: false }]);
        expect(await askHome({ allowList: () => Promise.resolve("no list") })!(["a.example"])).toEqual([]);
        await expect(askHome({ allowList: () => Promise.reject(new Error("the dock did not answer that")) })!(["a.example"])).rejects.toThrow("the dock did not answer that");
    });

    it("has no question where the library has none, and the screen has words for that", () => {
        // (What this tree's library has today: a question for one host, and no list.)
        expect(askHome({ allow: () => Promise.resolve(true) })).toBeUndefined();
        expect([askHome(undefined), askHome(null), askHome({}), askHome({ allowList: "soon" })]).toEqual([undefined, undefined, undefined, undefined]);
        expect(CANNOT_ASK).toBe("This network cannot ask yet.");
    });
});
