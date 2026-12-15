// What the boot does last by itself: the sign-up account and the miner's pot, and when it is left out.
import assert from "node:assert/strict";
import { test } from "node:test";

import { BOOT_TOKEN, SIGNUP_ACCOUNT, canBeMade, openingFor, switchSignupOn } from "../src/lib/boot-opening.ts";

const inviter = { account: "signupsvc", key: "-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\n" };

// (The faults: amounts in whole tokens where the chain counts its smallest units; the pot paid on a chain with no
// mining service, whose account does not exist: a boot that cannot be finished.)
test("a boot of the network's own packages opens sign-up and pays the pot, in the token's smallest units", () => {
    const { opening, why } = openingFor(["Accounts", "Genesis", "Tokens", "Mining"], inviter);
    assert.equal(why, undefined);
    assert.deepEqual(opening, { signupAccount: "signupsvc", signupKey: inviter.key, token: BOOT_TOKEN, fuel: 10_000_000n, balance: 1_000_000_000n, pot: 10_000_000_000n });
    assert.equal(openingFor(["Genesis", "Tokens"], inviter).opening.pot, 0n);
});

// (The faults: an action in the boot that must fail: a token that does not exist, an account with no key, a name
// the producer's account cannot make. Each leaves a chain that cannot be finished.)
test("nothing is put in the boot where it could fail for want of something, and why is said", () => {
    assert.match(openingFor(["Accounts", "Tokens", "Mining"], inviter).why, /no token/);
    assert.match(openingFor(["Genesis"], undefined).why, /no key/);
    assert.match(openingFor(["Genesis"], { account: "signupsvc", key: "" }).why, /no key/);
    for (const account of ["prod", "Signupsvc", "sign up", "a".repeat(19), ""]) assert.ok(openingFor(["Genesis"], { account, key: inviter.key }).why, account);
    for (const refused of [openingFor(["Tokens"], inviter), openingFor(["Genesis"], undefined)]) assert.equal(refused.opening, undefined);
});

// (The faults: the development sign-in, which checks nobody's identity, switched on for a production chain;
// sign-up switched on for an account that is not there.)
test("after the boot sign-up is switched on where the account is there; the development sign-in only on a development chain", async () => {
    const node = (ready, config) => {
        const saved = [];
        let asked = 0;
        return { saved, inviter: async () => ({ ready: typeof ready === "number" ? ++asked > ready : ready }), config: async () => config, save: async (c) => void saved.push(c) };
    };
    const off = { open: false, dev_provider: false, inviter: "signupsvc", gift: "100", max_per_day: 100, providers: [] };
    let n = node(true, off);
    assert.equal(await switchSignupOn(n, false, async () => {}), "on");
    assert.deepEqual(n.saved, [{ ...off, open: true }]);
    n = node(true, off);
    await switchSignupOn(n, true, async () => {});
    assert.deepEqual(n.saved, [{ ...off, open: true, dev_provider: true }]);
    // (Seen a few blocks later: waited for.)
    n = node(3, off);
    assert.equal(await switchSignupOn(n, false, async () => {}), "on");
    // (Already on: nothing is written.)
    n = node(true, { ...off, open: true });
    await switchSignupOn(n, false, async () => {});
    assert.deepEqual(n.saved, []);
    // (The account never appears: nothing is changed.)
    n = node(false, off);
    assert.equal(await switchSignupOn(n, false, async () => {}), "left");
    assert.deepEqual(n.saved, []);
});

// (The fault: the boot told to make `signup`, an account every chain already has: a chain that cannot be finished.)
test("the sign-up account's name is one the producer's account can make; the setting's first value is not", () => {
    assert.equal(canBeMade("signup"), false);
    assert.equal(canBeMade(SIGNUP_ACCOUNT), true);
});
