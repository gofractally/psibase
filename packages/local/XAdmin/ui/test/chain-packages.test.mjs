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
