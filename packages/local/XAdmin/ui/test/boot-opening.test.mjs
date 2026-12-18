// What the boot does last by itself: the sign-up account and the miner's pot, and when it is left out.
import assert from "node:assert/strict";
import { test } from "node:test";

import { BOOT_TOKEN, CHOICE_DEFAULTS, SIGNUP_ACCOUNT, canBeMade, coversWords, openingFor, settingForBoot, signupChoices, switchSignupOn } from "../src/lib/boot-opening.ts";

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

// (The faults: the amounts typed on the summary not the ones the boot pays (the defaults sent whatever was typed);
// whole tokens sent where the chain counts its smallest units; a pot paid on a chain with no mining service.)
test("the opening pays what was chosen on the summary, in the token's smallest units", () => {
    const { choices, refusal } = signupChoices({ gift: "10000", fund: "1001100", pot: "2500000.5" }, true);
    assert.equal(refusal, undefined);
    assert.equal(choices.gift, "10000");
    const { opening } = openingFor(["Genesis", "Tokens", "Mining"], inviter, choices);
    assert.deepEqual(opening, { signupAccount: "signupsvc", signupKey: inviter.key, token: BOOT_TOKEN, fuel: 10_000_000n, balance: 10_011_000_000n, pot: 25_000_005_000n });
    assert.equal(openingFor(["Genesis", "Tokens"], inviter, choices).opening.pot, 0n);
    // The fields as they start are the amounts the page has always given.
    const defaults = signupChoices({ ...CHOICE_DEFAULTS }, true).choices;
    assert.deepEqual(openingFor(["Genesis", "Mining"], inviter, defaults).opening, openingFor(["Genesis", "Mining"], inviter).opening);
    assert.equal(defaults.gift, "100");
});

// (The faults: a boot sent that pays more than the producer's account holds, which stops in its last step and
// leaves a chain that cannot be finished; a place rounded away; a refusal that does not say which field or what the
// limit is; an amount too small for anybody refused instead of said.)
test("the choices are checked before anything is sent, and a refusal names the field and the limit", () => {
    const refusal = (fields, withPot = true) => signupChoices({ ...CHOICE_DEFAULTS, ...fields }, withPot).refusal;
    assert.equal(refusal({}), undefined);
    assert.equal(refusal({ gift: "0" }), undefined);
    assert.equal(refusal({ gift: " 2.5 ", fund: "0.0001", pot: "0" }), undefined);
    assert.equal(refusal({ gift: "-1" }), 'Gift to each new person: "-1" is not an amount. Use digits only, such as 100 or 2.5.');
    assert.equal(refusal({ fund: "" }), "Paid into the sign-up account: an amount is needed. Use digits only, such as 100 or 2.5.");
    for (const bad of ["ten", "1,000", "1e3", "1.", ".5", "0x10"]) assert.match(refusal({ pot: bad }), /^Paid into the miner's pot: .* is not an amount\./, bad);
    assert.equal(refusal({ gift: "1.00001" }), 'Gift to each new person: "1.00001" has more than 4 decimal places, which is all the network\'s token has.');
    assert.equal(refusal({ gift: "90000000" }), undefined);
    assert.equal(refusal({ gift: "90000000.0001" }), "Gift to each new person: a gift can be 90,000,000 psi at most.");
    assert.match(refusal({ fund: "99999999999999999999999" }), /more than the network's token can hold/);
    // Together, to the last unit.
    assert.equal(refusal({ fund: "497000000", pot: "1000000" }), undefined);
    assert.equal(
        refusal({ fund: "497000000", pot: "1000000.0001" }),
        "The sign-up account and the miner's pot together can be paid 498,000,000 psi at most: your account starts with 500,000,000 psi and pays both.",
    );
    // (Where the boot pays no pot, the pot's field is not read.)
    assert.equal(refusal({ fund: "498000000", pot: "nothing" }, false), undefined);
    assert.equal(refusal({ fund: "498000000.0001" }, false), "The sign-up account can be paid 498,000,000 psi at most: your account starts with 500,000,000 psi and pays it.");
    // The gift is kept as typed, without zeros that say nothing.
    assert.equal(signupChoices({ ...CHOICE_DEFAULTS, gift: "0100.50" }, true).choices.gift, "100.5");
    assert.equal(signupChoices({ ...CHOICE_DEFAULTS, gift: "0.0" }, true).choices.gift, "0");
});

// (The faults: a count shown without "about"; "enough for about 0"; a count that stands still as the balance is
// raised with nothing said of why.)
test("the line under the fields: about how many, 0 said plainly, and the fuel's limit said when it is the limit", () => {
    const words = (fields) => coversWords(signupChoices({ ...CHOICE_DEFAULTS, ...fields }, true).choices.covers);
    assert.deepEqual(words({}), { line: "Enough for about 909 new people." });
    assert.deepEqual(words({ gift: "10000", fund: "1001100" }), { line: "Enough for about 100 new people." });
    assert.deepEqual(words({ gift: "10000", fund: "10011" }), { line: "Enough for about 1 new person." });
    assert.deepEqual(words({ gift: "10000", fund: "5000" }), { line: "Enough for 0 new people." });
    assert.deepEqual(words({ gift: "0", fund: "100000" }), { line: "Enough for about 1,846 new people.", limit: "Limited by the sign-up account's fuel." });
    assert.deepEqual(words({ gift: "100", fund: "400000000" }), { line: "Enough for about 1,846 new people.", limit: "Limited by the sign-up account's fuel." });
});

// (The faults: the gift chosen on the summary not kept by the node, so that new people are given the old one; the
// node's setting written when nothing changed; the account's name left as one the boot cannot make.)
test("before the boot the node's setting is given the chosen gift and a name the boot can make, and is left alone where it has both", () => {
    const config = { open: false, inviter: "signupsvc", gift: "100", max_per_day: 100 };
    assert.equal(settingForBoot(config, "100"), undefined);
    assert.equal(settingForBoot(config, undefined), undefined);
    assert.deepEqual(settingForBoot(config, "10000"), { ...config, gift: "10000" });
    assert.deepEqual(settingForBoot({ ...config, inviter: "signup" }, undefined), { ...config, inviter: SIGNUP_ACCOUNT });
    assert.deepEqual(settingForBoot({ ...config, inviter: "signup" }, "5"), { ...config, inviter: SIGNUP_ACCOUNT, gift: "5" });
});
