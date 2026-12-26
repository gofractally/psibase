// node test/tickets-parity.mjs RUST_RELEASE CPP_RELEASE
// Exercise the actual rebuilt modules. The reference test chain's ordinary
// chain_test entry uses its built-in ledger, so stage all three slots explicitly.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { schemaPaths } from "../cargo-schema.mjs";
import { createRuntime } from "../sdk/test-chain.mjs";

const [, , rustDir, cppDir] = process.argv;
assert(rustDir && cppDir, "Pass the Rust release and C++ release directories.");
const load = (root, path) => readFile(resolve(root, path));
const json = async (name) =>
  JSON.parse(await readFile(new URL(name, import.meta.url)));
const { steps } = await json("../examples/tickets/tests/chain.json");
// Signed claims from the test kit's native.json transactions, indexed by scan
// number. These include deliberate failures, such as the altered signature.
const evidence = await json("./tickets-evidence.json");
const now = steps[0].actions[0].args.starts;
const id = steps[5].actions.find((a) => a.method === "buy").args.id;
const slots = ["tickets", "tickets+1", "verify-tkt"];
const sha = (data) => createHash("sha256").update(data).digest("hex");

for (const path of schemaPaths) {
  const rust = await load(rustDir, path);
  assert(rust.length, path);
  assert.deepEqual(await load(cppDir, path), rust, path);
}

async function exercise(dir) {
  const run = await createRuntime();
  const wasm = await Promise.all(
    slots.map((name) => load(dir, "server/" + name + ".wasm")),
  );
  const services = wasm.map(sha);
  const module = new WebAssembly.Module(wasm[0]);
  for (const symbol of [
    ...WebAssembly.Module.imports(module),
    ...WebAssembly.Module.exports(module),
  ])
    assert.doesNotMatch(
      symbol.name,
      /^(tk_|cpp_)/,
      "Unlinked or exported bridge symbol",
    );

  const send = (msg) => run("chain_live", JSON.stringify({ now, ...msg }));
  const boot = () => {
    run.stageServices(wasm);
    const reply = send({ op: "boot", seed: false, services });
    assert(reply.ok, reply.error);
    for (const [index, name] of slots.entries()) {
      const slot = reply.services.find((s) => s.account === name);
      assert.equal(slot.source, "project");
      assert.equal(slot.sha256, services[index]);
    }
  };
  const results = [];
  const submit = (user, actions, expect = "ok", proofs = []) => {
    const reply = send({ op: "submit", user, actions, evidence: proofs });
    const { ok, error, events, block } = reply;
    if (expect === "ok") assert(ok, error);
    else {
      assert(
        !ok && error.includes(expect),
        "Expected " + expect + ", received " + (error || "success"),
      );
      assert.equal(events, undefined, "A rejected transaction emitted events.");
    }
    // Compare cross-service behavior and exact action return bytes as well as
    // changes observed by clients. C++ and Rust may open DB handles differently.
    const calls = reply.trace.filter((entry) =>
      /^(tickets|tokens|nft)\./.test(entry),
    );
    if (ok && actions.some((action) => action.method === "buy")) {
      const purchase = calls.slice(calls.indexOf("tickets.buy"));
      assert(purchase.includes("tokens.transfer"));
      assert(purchase.includes("tokens.getescrow"));
      assert(purchase.includes("nft.credit"));
      assert(purchase.includes("nft.debit"));
      assert(purchase.includes("tickets.nftmoved"));
      // EventWire body: service at 2, type at 10, data offset relative to 2
      // at 18. The high byte of the type contains the event kind and flags.
      const buy = actions.find((a) => a.method === "buy").args;
      const issued = [];
      for (const event of events) {
        if (event.kind !== 0 || event.service !== "tickets") continue;
        const body = Buffer.from(event.bytes, "hex");
        const bit = body.readBigUInt64LE(10) & ((1n << 56n) - 1n);
        assert.notEqual(bit, 1n, "Sales must not resend published terms");
        if (bit !== 1n << 9n) continue;
        assert.equal(event.readers, null);
        issued.push(body.length - (2 + body.readUInt16LE(18)));
      }
      assert.deepEqual(issued, buy.resale ? [] : [21]);
    }
    results.push({ ok, error, events, block, calls, returns: reply.returns });
    return reply;
  };
  const read = (user, query) => {
    const response = send({
      op: "query",
      user,
      service: "tickets",
      path: "/graphql",
      body: Buffer.from(query).toString("hex"),
    });
    assert.equal(response.status, 200, response.error);
    const { data, errors } = JSON.parse(
      Buffer.from(response.body, "hex").toString(),
    );
    assert(!errors, JSON.stringify(errors));
    results.push({ user, data });
    return data;
  };

  boot();
  for (const step of steps) {
    const signed = evidence[step.actions[0].args?.scan];
    const reply = submit(
      step.as,
      step.actions,
      step.expect,
      signed ? [signed] : [],
    );
    if (signed && reply.ok) assert(reply.trace.includes("verify-r1.verifysys"));
  }
  const count = results.reduce(
    (total, r) => total + (r.events?.length || 0),
    0,
  );
  assert.equal(count, 59);
  for (const user of ["", "alice", "bob", "carol", "door", "other"]) {
    const data = read(
      user,
      "{ desk { tickets { id used } events { id issued } stats { admitted } ushers { account } } roster(event:1) { account } receipt(event:1,id:" +
        id +
        ") { block } }",
    );
    assert.equal(data.desk.events[0].issued, 1);
    assert.equal(data.desk.tickets.length, Number(user === "bob"));
    assert.deepEqual(data.desk.ushers, user === "door" ? [{ account: "door" }] : []);
    assert.deepEqual(data.roster, user === "alice" ? [{ account: "door" }] : []);
    assert.equal(Boolean(data.receipt), user === "door");
  }

  // A second ledger exercises ABI boundaries and the other NFT movements.
  boot();
  const create = steps[0].actions[0];
  const price = create.args.prices[0];
  const invalid = (fields, error) =>
    submit(
      "alice",
      [{ ...create, args: { ...create.args, ...fields } }],
      error,
    );
  invalid({ title: "\u3000" }, "invalid event name");
  invalid({ venue: "é".repeat(121) }, "invalid venue");
  invalid({ brochure: "x".repeat(7169) }, "brochure too long");
  invalid({ capacity: 0 }, "invalid event dates");
  invalid({ prices: [] }, "choose one to eight");
  invalid({ prices: Array(9).fill(price) }, "choose one to eight");
  invalid({ prices: [price, price] }, "duplicate price");
  submit("alice", [create]);
  const assign = steps[1].actions[0];
  submit("alice", [assign]);
  assert.equal(submit("alice", [assign]).events?.length ?? 0, 0);
  submit("alice", [{ ...assign, args: { ...assign.args, active: false } }]);
  submit("bob", steps[5].actions);
  const bind = steps[5].actions.find((a) => a.method === "bind");
  submit(
    "bob",
    [{ ...bind, args: { ...bind.args, key: "ff" } }],
    "invalid ticket key",
  );
  submit("bob", [bind], "ticket revision changed");
  submit("bob", steps[7].actions);
  const nft = (method) => ({
    service: "nft",
    method,
    args: { nftId: id, memo: "" },
  });
  submit("bob", [nft("uncredit")]);
  const desk = "{ desk { listings { id } tickets { id revision } } }";
  assert.equal(read("bob", desk).desk.listings.length, 0);
  submit("bob", [{ service: "nft", method: "burn", args: { nftId: id } }]);
  assert.equal(read("bob", desk).desk.tickets.length, 0);
  return { hash: services[0], results };
}

const rust = await exercise(rustDir);
const cpp = await exercise(cppDir);
assert.notEqual(rust.hash, cpp.hash, "Both builds selected the same ledger.");
assert.deepEqual(cpp.results, rust.results);
console.log(
  "Rust and C++ match on",
  schemaPaths.length,
  "schemas,",
  steps.length,
  "reference transactions, all 59 UI events, access checks and edge cases.",
);
