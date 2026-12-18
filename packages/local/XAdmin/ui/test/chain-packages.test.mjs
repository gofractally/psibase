// WHICH PACKAGES A CHAIN IS BOOTED WITH (src/lib/chain-packages.ts;
// gofractally/psibase#2529). The node's `/packages/index.json` lists two
// scopes: "network" (packages of a chain) and "local" (the node's own
// services: XAdmin, XHttp, ...). A node service handed to a boot fails it
// part-way ("native WASM imports env.vault, which is not a host function"),
// and a boot that fails part-way leaves a chain that cannot be finished.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import {
    producerNameRefusal, bootPackageList, chainPackages } from "../src/lib/chain-packages.ts";

const pack = (name, scope, depends = []) => ({ name, version: "1.0.0", description: "", depends: depends.map((d) => ({ name: d, version: "^1.0.0" })), accounts: [], file: `${name}.psi`, sha256: "00", ipfs: "b", ...(scope ? { scope } : {}) });
const index = [pack("Accounts", "network"), pack("Tokens", "network", ["Accounts"]), pack("XAdmin", "local"), pack("XHttp", "local"), pack("Old"), pack("DevDefault", "network", ["Accounts", "Tokens"])];
const id = (name) => `${name}:1.0.0`;
/** A resolver that gives every chosen package and what it depends on, from the index it is given; what it was given is kept. */
const resolver = () => {
    const calls = [];
    const resolve = (given, names) => {
        calls.push({ given: given.map((p) => p.name), names });
        const out = new Map();
        const add = (name) => {
            const p = given.find((x) => x.name === name);
            if (!p) throw new Error(`no package ${name}`);
            p.depends.forEach((d) => add(d.name));
            out.set(name, p);
        };
        names.forEach(add);
        return [...out.values()];
    };
    return { calls, resolve };
};

test("the picker's list: the chain's packages only, none of the node's services", () => {
    // (The fault: the whole index offered. A package with no scope, from an older index, is a chain's.)
    assert.deepEqual(chainPackages(index).map((p) => p.name), ["Accounts", "Tokens", "Old", "DevDefault"]);
});

test("a selection that holds a node service is refused, by name, before anything is resolved or built", () => {
    const r = resolver();
    // (The fault: filtering only what the picker draws: a selection that got one in some other way goes to the boot.)
    assert.throws(() => bootPackageList(index, [id("Tokens"), id("XAdmin")], r.resolve), /^Error: XAdmin is a node service, not a chain package\b/);
    assert.throws(() => bootPackageList(index, [id("XHttp"), id("XAdmin")], r.resolve), /XHttp, XAdmin are node services, not chain packages|XAdmin, XHttp are node services, not chain packages/);
    assert.equal(r.calls.length, 0);
});

test("what the chosen packages depend on is looked for among the chain's packages only", () => {
    const r = resolver();
    assert.deepEqual(bootPackageList(index, [id("DevDefault")], r.resolve).map((p) => p.name), ["Accounts", "Tokens", "DevDefault"]);
    // (The fault: resolving over the whole index, where a dependency can be met by a node service.)
    assert.deepEqual(r.calls, [{ given: ["Accounts", "Tokens", "Old", "DevDefault"], names: ["DevDefault"] }]);
    // A chain package that names a node service cannot be resolved at all: said, not booted.
    const bad = [...index, pack("Leaky", "network", ["XAdmin"])];
    assert.throws(() => bootPackageList(bad, [id("Leaky")], resolver().resolve), /no package XAdmin/);
});

test("whatever the resolver gives back, a node service among it is refused", () => {
    // (The fault: trusting the resolved list.)
    const all = () => index;
    assert.throws(() => bootPackageList(index, [id("Tokens")], all), /XAdmin, XHttp are node services, not chain packages/);
});

test("a producer name that one of the boot's packages holds is refused before anything is sent", () => {
    const packs = [
        { name: "Accounts", accounts: ["accounts"] },
        { name: "ReservedNames", accounts: ["admin", "www", "adm1n"] },
        { name: "NoAccounts" },
    ];
    // A name nobody holds: `prod`, the default, among them. (The fault: the default reserved, which stopped every such boot in its last step.)
    assert.equal(producerNameRefusal(packs, "prod"), undefined);
    assert.equal(producerNameRefusal(packs, "danpro"), undefined);
    // Held: said in words that name the name. (The fault: the boot sent and left part-way, where it cannot be finished.)
    assert.match(producerNameRefusal(packs, "admin"), /^admin is a name this network reserves/);
    assert.match(producerNameRefusal(packs, " adm1n "), /^adm1n is a name this network reserves/);
    assert.match(producerNameRefusal(packs, "accounts"), /^accounts is the account of the package Accounts/);
    assert.match(producerNameRefusal(packs, "fndrkey"), /holds this node's key/);
});

// THE SIGN-UP ACCOUNT'S NAME, as the node has it set, against the packages a chain is about to be booted with.
// FAULTS: a boot sent with a sign-up account that one of its packages makes (or that is the producer, or the
// account holding the node's key for it): the chain refuses the boot's own last step with "account already exists"
// and can never be finished (walked on 2026-12-15 with `producers`); a name nobody holds refused; a hand-kept list
// of names in place of the packages' own.
test("a sign-up account that one of the boot's packages makes, or that the boot itself makes, is refused in words before anything is sent", async () => {
    const { signupAccountRefusal, signupAccountOfBoot, SIGNUP_DEFAULT } = await import("../src/lib/chain-packages.ts");
    const { canBeMade, SIGNUP_ACCOUNT } = await import("../src/lib/boot-opening.ts");
    const packs = [
        { name: "Producers", accounts: ["producers"] },
        { name: "VirtualServer", accounts: ["virtual-server", "r-vserver"] },
        { name: "ReservedNames", accounts: ["admin", "administrator"] },
        { name: "NoAccounts" },
    ];
    const change = "Change the sign-up account's name under Setup, Sign-up, and create the network again.";
    assert.equal(signupAccountRefusal(packs, "producers", "prod"), `The sign-up account is set to producers, which is the account of the package Producers. ${change}`);
    assert.equal(signupAccountRefusal(packs, "r-vserver", "prod"), `The sign-up account is set to r-vserver, which is the account of the package VirtualServer. ${change}`);
    assert.equal(signupAccountRefusal(packs, "administrator", "prod"), `The sign-up account is set to administrator, which is a name this network reserves. ${change}`);
    // The boot's own accounts: the producer, and the account that holds the node's key for it.
    assert.match(signupAccountRefusal(packs, "prodnode1", "prodnode1"), /which is the producer's own name/);
    assert.match(signupAccountRefusal(packs, "fndrkey", "prod"), /holds this node's key/);
    // A name the chain keeps for node services.
    assert.match(signupAccountRefusal(packs, "x-signups", "prod"), /begin with x- are kept/);
    // A name nobody holds, the page's own among them: taken.
    assert.equal(signupAccountRefusal(packs, "signupsvc", "prod"), undefined);
    assert.equal(signupAccountRefusal(packs, "welcomers", "prod"), undefined);
    // The same name with other packages: what is refused comes from the packages, not from a list kept here.
    assert.equal(signupAccountRefusal([{ name: "Other", accounts: ["other"] }], "producers", "prod"), undefined);
    assert.match(signupAccountRefusal([{ name: "Welcome", accounts: ["welcomers"] }], "welcomers", "prod"), /the account of the package Welcome/);
    // WHICH NAME THE BOOT USES: the setting where it can be made; the page's own name for the service's first value
    // (and for what is no name that can be made), as before. A setting that collides is NOT swapped for another
    // name behind the operator's back: it is refused.
    assert.equal(SIGNUP_DEFAULT, "signup");
    assert.equal(signupAccountOfBoot("signup", canBeMade, SIGNUP_ACCOUNT), "signupsvc");
    assert.equal(signupAccountOfBoot("producers", canBeMade, SIGNUP_ACCOUNT), "producers");
    assert.equal(signupAccountOfBoot("welcomers", canBeMade, SIGNUP_ACCOUNT), "welcomers");
    assert.match(signupAccountRefusal(packs, signupAccountOfBoot("producers", canBeMade, SIGNUP_ACCOUNT), "prod"), /Producers/);
    assert.equal(signupAccountRefusal(packs, signupAccountOfBoot("signup", canBeMade, SIGNUP_ACCOUNT), "prod"), undefined);
});
