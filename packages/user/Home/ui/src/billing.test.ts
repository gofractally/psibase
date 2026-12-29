import { describe, expect, it } from "vitest";

import { askBilling, billing, billingOf, keyWords } from "./billing";

const tick = () => new Promise<void>((done) => setTimeout(done, 0));

/** A node that answers each request with the next of `replies` (the last one again after that); `asked`: what it was asked, in order. */
const nodeOf = (...replies: ({ ok?: boolean; body: unknown } | "fails" | "no json")[]) => {
    const asked: unknown[] = [];
    const fetcher = (async (input: unknown, init?: RequestInit) => {
        const reply = replies[Math.min(asked.length, replies.length - 1)];
        asked.push([input, init?.method, (init?.headers as Record<string, string> | undefined)?.["Content-Type"], init?.body, init?.cache, init?.signal instanceof AbortSignal]);
        if (reply === "fails") throw new TypeError("the request failed");
        if (reply === "no json") return { ok: true, json: async () => Promise.reject(new SyntaxError("not JSON")) };
        return { ok: reply.ok ?? true, json: async () => reply.body };
    }) as unknown as typeof fetch;
    return { fetcher, asked };
};
const names = (app: string | null) => ({ body: { data: { billingService: app } } });

describe("the chain's answer, read strictly (billingOf)", () => {
    it("THE CHAIN NAMES AN APP: that app, whatever it is called", () => {
        expect(["vserver", "fuel", "shop"].map((app) => billingOf({ data: { billingService: app } }))).toEqual(["vserver", "fuel", "shop"]);
    });

    it("THE CHAIN NAMES NONE: `null` in an answer with no error is \"nobody bills\"", () => {
        expect([billingOf({ data: { billingService: null } }), billingOf({ data: { billingService: null }, errors: [] })]).toEqual([null, null]);
    });

    it("AN ANSWER WITH AN ERROR IS NOT READ, and is never \"nobody bills\", whatever its data says", () => {
        const failed = { message: "the field is not known" };
        for (const reply of [{ errors: [failed] }, { errors: [failed], data: null }, { errors: [failed], data: { billingService: null } }, { errors: [failed], data: { billingService: "vserver" } }, { errors: "failed", data: { billingService: null } }])
            expect(billingOf(reply), JSON.stringify(reply)).toBeUndefined();
    });

    it("NO DATA, NO SUCH MEMBER, OR A VALUE THAT IS NO APP'S NAME: not read", () => {
        for (const reply of [undefined, null, "vserver", 7, {}, { data: null }, { data: "vserver" }, { data: {} }, { data: { billing: "vserver" } }, { data: { billingService: "" } }, { data: { billingService: "Not An App" } }, { data: { billingService: 7 } }, { data: { billingService: ["vserver"] } }, { data: { billingService: false } }])
            expect(billingOf(reply), JSON.stringify(reply)).toBeUndefined();
    });
});

describe("the request: the chain's read, asked through the dock's own host for the account signed in (askBilling)", () => {
    it("a POST of the read's text at the transaction service's door, PAST THE BROWSER'S CACHE, that is given up after a time; what the node answers is read", async () => {
        const node = nodeOf(names("vserver"));
        expect([await askBilling(node.fetcher)("alice"), node.asked]).toEqual(["vserver", [["/proxy/transact/graphql", "POST", "application/graphql", "query { billingService }", "no-store", true]]]);
    });

    it("the chain names none: `null`", async () => {
        expect(await askBilling(nodeOf(names(null)).fetcher)("alice")).toBe(null);
    });

    it("A VISITOR IS ASKED FOR NOTHING: no request of the node, and nothing read (nor before it is known who is signed in)", async () => {
        const node = nodeOf(names("vserver"));
        const read = [];
        for (const nobody of [null, undefined, ""]) read.push(await askBilling(node.fetcher)(nobody));
        expect([read, node.asked]).toEqual([[undefined, undefined, undefined], []]);
    });

    it("THE NODE REFUSES: not read, whatever the body of the refusal says (fault caught: a refusal whose body reads as \"nobody bills\")", async () => {
        expect(await askBilling(nodeOf({ ok: false, body: { data: { billingService: null } } }).fetcher)("alice")).toBeUndefined();
    });

    it("the request fails, or what comes is no JSON: not read", async () => {
        expect([await askBilling(nodeOf("fails").fetcher)("alice"), await askBilling(nodeOf("no json").fetcher)("alice")]).toEqual([undefined, undefined]);
    });
});

describe("the chain's word, kept for the load (billing)", () => {
    /** The word over an asking that answers the next of `answers` each time (`Error`: it fails); `asks`: how often it was asked. */
    const wordOf = (...answers: (string | null | undefined | Error)[]) => {
        let asks = 0;
        const word = billing(async () => {
            const said = answers[asks++];
            if (said instanceof Error) throw said;
            return said;
        });
        return { word, asks: () => asks };
    };

    it("nothing is asked until it is read, and until then it is not known", () => {
        const { word, asks } = wordOf("vserver");
        expect([word.app, asks()]).toEqual([undefined, 0]);
    });

    it("THE CHAIN NAMES AN APP: had from the first read on, and not asked for again", async () => {
        const { word, asks } = wordOf("fuel", "shop");
        expect([await word.read(), word.app, await word.read(), word.app, asks()]).toEqual(["fuel", "fuel", "fuel", "fuel", 1]);
    });

    it("THE CHAIN NAMES NONE: \"nobody bills\" is an answer too, kept and not asked for again", async () => {
        const { word, asks } = wordOf(null, "shop");
        expect([await word.read(), word.app, await word.read(), word.app, asks()]).toEqual([null, null, null, null, 1]);
    });

    it("THE READ FAILS, THEN ANSWERS: a failure is not \"nobody\" and keeps nothing; each read after it asks again, and the answer is then the load's", async () => {
        const { word, asks } = wordOf(undefined, new Error("the request failed"), "fuel", "shop");
        const seen = [];
        for (let i = 0; i < 4; i++) seen.push([await word.read(), word.app, asks()]);
        expect(seen).toEqual([[undefined, undefined, 1], [undefined, undefined, 2], ["fuel", "fuel", 3], ["fuel", "fuel", 3]]);
    });

    it("two reads under way together wait for ONE request; a read after that one failed asks anew", async () => {
        const says: ((said: string | null | undefined) => void)[] = [];
        const word = billing(() => new Promise((done) => says.push(done)));
        const got: unknown[] = [];
        void word.read().then((said) => got.push(said));
        void word.read().then((said) => got.push(said));
        await tick();
        const together = [says.length, [...got]];
        says[0](undefined);
        await tick();
        const missed = [[...got], word.app];
        void word.read().then((said) => got.push(said));
        await tick();
        says[1]?.(null);
        await tick();
        expect([together, missed, says.length, got, word.app]).toEqual([[1, []], [[undefined, undefined], undefined], 2, [undefined, undefined, null], null]);
    });

    it("THE WHOLE ROAD, from a node that refuses, then answers an error, then answers the read: no app until the read is had, then that app, and the node is asked no more", async () => {
        const node = nodeOf({ ok: false, body: {} }, { body: { errors: [{ message: "the field is not known" }] } }, names("fuel"));
        const word = billing(() => askBilling(node.fetcher)("alice"));
        const seen = [];
        for (let i = 0; i < 4; i++) seen.push([await word.read(), node.asked.length]);
        expect(seen).toEqual([[undefined, 1], [undefined, 2], ["fuel", 3], ["fuel", 3]]);
    });
});

describe("what the account's panel says of removing a published key, by the chain's word (keyWords)", () => {
    /** The three sentences, with `cost` as what the removal is said to be. */
    const account = (cost: string) =>
        `The key published for your account was not made by the passkey on this device, so what people seal to you with it cannot be opened here. It may come from another passkey of yours. Press to remove it (${cost}): this device's key is then published with the next thing you do on this network. Devices that use the other passkey will then be the ones that cannot open what is new.`;
    const inShop = (cost: string) =>
        `The key published for you in shop was not made by the passkey on this device, so what people seal to you in shop cannot be opened here. It may come from another passkey of yours. Press to remove it (${cost}): shop then publishes this device's key with the next thing you do there. Devices that use the other passkey will then be the ones that cannot open what is new.`;
    const PAID = "one transaction of your account's, paid from your fuel";
    const PLAIN = "one transaction of your account's";

    describe("THE CHAIN NAMES AN APP THAT BILLS, whatever it is called: the transaction is said to be paid from the account's fuel", () => {
        it("the account's own row", () => {
            expect([keyWords("vserver").account, keyWords("fuel").account]).toEqual([account(PAID), account(PAID)]);
        });

        it("an app's row: the app named is the row's, not the one that bills", () => {
            expect([keyWords("vserver").app("shop"), keyWords("fuel").app("shop")]).toEqual([inShop(PAID), inShop(PAID)]);
        });

        it("while the removal is under way", () => {
            expect([keyWords("vserver").removing, keyWords("fuel").removing]).toEqual(["Removing… One transaction of your account's, paid from your fuel.", "Removing… One transaction of your account's, paid from your fuel."]);
        });
    });

    describe("THE CHAIN NAMES NONE, nobody bills: no fuel is named, there is none", () => {
        it("the account's own row", () => {
            expect(keyWords(null).account).toBe(account(PLAIN));
        });

        it("an app's row", () => {
            expect(keyWords(null).app("shop")).toBe(inShop(PLAIN));
        });

        it("while the removal is under way", () => {
            expect(keyWords(null).removing).toBe("Removing… One transaction of your account's.");
        });
    });

    describe("THE CHAIN'S WORD IS NOT READ: no fuel is named, the dock knows of none", () => {
        it("the account's own row", () => {
            expect(keyWords(undefined).account).toBe(account(PLAIN));
        });

        it("an app's row", () => {
            expect(keyWords(undefined).app("shop")).toBe(inShop(PLAIN));
        });

        it("while the removal is under way", () => {
            expect(keyWords(undefined).removing).toBe("Removing… One transaction of your account's.");
        });
    });
});
