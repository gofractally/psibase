// Who bills is the chain's to say (src/lib/billing.ts): the admin page asks
// Transact which account bills, and asks that account and pays into what it
// holds. Where Transact names none the network has no billing service: the
// Node Specs tab says so in one sentence, and the sign-up account is made
// with no fuel payment.
//
// The node is stood in for here: each stand-in writes what it was asked,
// and of which service, into a list.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { NO_BILLING_SERVICE, nodeSpecs, signupPayments, whoBills } from "../src/lib/billing.ts";
import { NotUnderstood } from "../src/lib/node-answers.ts";

/** A node whose services answer `answers[service]`; `asked` is what was asked, in order. */
const node = (answers) => {
    const asked = [];
    const ask = async (query, { service }) => {
        asked.push([service, query.replace(/\s+/g, " ").trim()]);
        if (!(service in answers)) throw new Error(`${service} did not answer`);
        return answers[service];
    };
    return { ask, asked };
};

const WHO = ["transact", "{ billingService }"];
const SPECS = "{ getServerSpecs { netBps storageBytes recommendedMinMemoryBytes } }";

test("who bills is what transact names: an account, or none", async () => {
    for (const named of ["biller", "fuel", null]) {
        const { ask, asked } = node({ transact: { billingService: named } });
        assert.equal(await whoBills(ask), named);
        assert.deepEqual(asked, [WHO]);
    }
});

test("an answer that does not say who bills is never taken for nobody bills", async () => {
    // (The faults: a missing field, an empty name or no answer at all read as "none", and fuel left unpaid on a network that bills.)
    for (const answer of [{}, { billingService: "" }, { billingService: 7 }, { billing: null }, null, undefined, "biller"]) {
        const { ask } = node({ transact: answer });
        await assert.rejects(whoBills(ask), (e) => e instanceof NotUnderstood && e.route === "transact, billingService", JSON.stringify(answer));
    }
    // A request that failed is the request's own error.
    await assert.rejects(whoBills(node({}).ask), /transact did not answer/);
    await assert.rejects(nodeSpecs(node({}).ask), /transact did not answer/);
});

test("the specs of a node are asked of the account transact names, whatever its name", async () => {
    for (const billing of ["biller", "fuel"]) {
        const { ask, asked } = node({
            transact: { billingService: billing },
            // (64-bit figures come as numbers or as digits: src/lib/node-answers.ts.)
            [billing]: { getServerSpecs: { netBps: 1000000000, storageBytes: "2000000000000", recommendedMinMemoryBytes: 34359738368 } },
        });
        assert.deepEqual(await nodeSpecs(ask), { billing, bandwidthBps: 1000000000, storageBytes: 2000000000000, recommendedMinMemoryBytes: 34359738368 });
        assert.deepEqual(asked, [WHO, [billing, SPECS]]);
    }
});

test("where transact names none: nothing more is asked, and the tab has one sentence to say", async () => {
    // (Every other service would answer: none of them is asked.)
    const specs = { getServerSpecs: { netBps: 1, storageBytes: 1, recommendedMinMemoryBytes: 1 } };
    const { ask, asked } = node({ transact: { billingService: null }, vserver: specs, fuel: specs });
    assert.deepEqual(await nodeSpecs(ask), { billing: null });
    assert.deepEqual(asked, [WHO]);
    assert.match(NO_BILLING_SERVICE, /^This network has no billing service[^.]*\.$/);
});

test("a billing service whose answer is not understood: the error names it, and nothing is made up", async () => {
    for (const answer of [{}, { getServerSpecs: null }, { getServerSpecs: { netBps: 1, storageBytes: 1 } }, { getServerSpecs: { netBps: "fast", storageBytes: 1, recommendedMinMemoryBytes: 1 } }]) {
        const { ask } = node({ transact: { billingService: "biller" }, biller: answer });
        await assert.rejects(nodeSpecs(ask), (e) => e instanceof NotUnderstood && e.route === "biller, getServerSpecs", JSON.stringify(answer));
    }
    await assert.rejects(nodeSpecs(node({ transact: { billingService: "biller" } }).ask), /biller did not answer/);
});

test("opening sign-up on a network that bills: the fuel goes to the account that bills, in the network's token", () => {
    for (const billing of ["biller", "fuel"]) {
        assert.deepEqual(signupPayments(billing, { token: 7, precision: 4 }, { fuel: "1000", balance: "2.5" }), {
            fuel: { billing, token: 7, amount: 10000000n },
            token: 7,
            balance: 25000n,
        });
    }
    // A billing service that names no token yet: there is nothing to pay in, and it is said.
    for (const info of [{}, { token: null, precision: null }, { token: 7 }, { precision: 4 }])
        assert.throws(() => signupPayments("biller", info, { fuel: "1000", balance: "100000" }), /bills in no token yet/, JSON.stringify(info));
    // An amount that is none is refused before anything is sent.
    assert.throws(() => signupPayments("biller", { token: 7, precision: 4 }, { fuel: "ten", balance: "1" }), /not an amount/);
});

test("opening sign-up where nobody bills: nothing is paid, whatever the fields hold", () => {
    // (The fault: the account's making refused for want of a token that a network with no billing service never has.)
    assert.equal(signupPayments(null, {}, { fuel: "1000", balance: "100000" }), null);
    assert.equal(signupPayments(null, { token: null, precision: null }, { fuel: "", balance: "ten" }), null);
    assert.equal(signupPayments(null, { token: 7, precision: 4 }, { fuel: "1000", balance: "100000" }), null);
});
