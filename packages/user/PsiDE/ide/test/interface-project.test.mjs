import assert from "node:assert/strict";
import { test } from "node:test";
import { join } from "node:path";
import { home, readTree } from "../host.mjs";
import {
  compareContracts,
  encode,
  json,
  pack,
  sha256,
} from "../interface-compat.mjs";
import {
  catalogSchemas,
  resolveInterfaces,
  pinInterface,
  readLock,
  writeLock,
} from "../interface-project.mjs";
import {
  checkDependencies,
  checkReleaseDependencies,
  dependencyTool,
} from "../dependency-reads.mjs";
import { libraryPlan, vendorLibrary } from "../project-libraries.mjs";
import { publishWithHome } from "../publish.mjs";
import { fingerprint } from "../files.mjs";

const tickets = await readTree(join(home, "examples/tickets"));
const catalog = await catalogSchemas();
const target = (services) => ({
  contract: async (name) => pack(services[name]),
});
const draft = new Map([["pside.json", pack({ name: "Test" })]]);
const pin = async () =>
  (
    await dependencyTool(draft, {
      action: "add",
      account: "tokens",
      methods: "transfer,getToken",
    })
  ).files;

test("a pin is independent of SDK upgrades and rejects undeclared calls and schema shadowing", async () => {
  const files = await pin();
  assert.deepEqual([...draft.keys()], ["pside.json"]);
  const { generated } = await resolveInterfaces(files);
  for (const path of [
    "rust/Cargo.toml",
    "rust/src/lib.rs",
    "cpp/include/services/user/Tokens.hpp",
  ])
    assert.ok(generated.has("deps/tokens/" + path));
  assert.deepEqual(readLock(files).interfaces.tokens.methods, [
    "getToken",
    "transfer",
  ]);
  const conflict = new Map([...files, ...generated]);
  await assert.rejects(resolveInterfaces(conflict), /conflicts/);
  files.set("services/ledger.cpp", encode("\n to<Tokens>().setOffer(foo);"));
  await assert.rejects(resolveInterfaces(files), /ledger.cpp:2.*setOffer/);
  files.set("deps/tokens/contract.json", pack({}));
  await assert.rejects(resolveInterfaces(files), /modified pinned schema/);
});

test("compatible changes report drift while removed actions identify Tickets call sites", async () => {
  const other = structuredClone(catalog);
  delete other.tokens.actions.freeze;
  other.tokens.actions.added = other.tokens.actions.transfer;
  const files = await pin();
  let report = await checkDependencies(files, { target: target(other) });
  assert.ok(report.ok);
  assert.equal(report.rows[0].status, "compatible");
  delete other.tokens.actions.transfer;
  for (const implementation of ["rust", "cpp"]) {
    const manifest = json(tickets.get("pside.json"));
    const app = new Map(tickets).set(
      "pside.json",
      pack({ ...manifest, implementation }),
    );
    report = await checkDependencies(app, { target: target(other) });
    assert.equal(report.ok, false);
    const row = report.rows.find((r) => r.account === "tokens");
    assert.equal(row.status, "incompatible");
    const issue = row.issues.find((i) => i.path === "transfer");
    assert.equal(issue.code, "function-removed");
    assert.equal(
      issue.sites[0].path,
      "services/tickets." + (implementation === "cpp" ? "cpp" : "rs"),
    );
    assert.ok(issue.sites[0].line > 0);
  }
  report = await checkDependencies(files, {
    target: {
      contract: () => {
        throw Error("offline");
      },
    },
  });
  assert.equal(report.rows[0].status, "unverified");
  assert.equal(report.ok, false);
  const missing = new Map(tickets);
  const pins = readLock(missing);
  delete pins.interfaces.tokens;
  writeLock(missing, pins);
  await assert.rejects(
    resolveInterfaces(missing),
    /missing service interfaces.*tokens/,
  );
});

test("dependency checks overlap at most four accounts and report in lock order", async t => {
  const names = ["alpha", "beta", "delta", "echo", "gamma", "theta"];
  let files = draft;
  for (const account of [...names].reverse()) {
    files = await pinInterface(files, {
      account,
      from: { ...catalog.nop, service: account },
    });
  }
  let active = 0, peak = 0;
  const finished = [];
  const network = "https://apps.example";
  t.mock.method(globalThis, "fetch", async (where, { method }) => {
    const url = new URL(where);
    assert.equal(url.origin + url.pathname, "https://packages.apps.example/schema");
    assert.equal(method, "GET");
    const account = url.searchParams.get("service");
    peak = Math.max(peak, ++active);
    await new Promise(resolve => setImmediate(resolve));
    if (account === names[0]) await new Promise(resolve => setImmediate(resolve));
    --active;
    finished.push(account);
    if (account === "delta") return new Response(null, { status: 503 });
    return new Response(files.get("deps/" + account + "/contract.json"));
  });
  const report = await checkDependencies(files, { network });
  assert.equal(peak, 4);
  assert.notEqual(finished[0], names[0]);
  assert.deepEqual(finished.sort(), names);
  assert.equal(report.ok, false);
  assert.deepEqual(report.rows.map(row => row.account), names);
  assert.match(report.rows[2].issues[0].reason, /503/);
  assert.equal(report.rows.filter(row => row.status === "exact").length, 5);
  finished.length = 0;
  const next = await dependencyTool(files, { action: "check", network });
  assert.deepEqual(finished.sort(), names);
  assert.deepEqual(next.report, report);
});

test("PSIO request and response variants evolve in opposite directions", () => {
  const schema = structuredClone(catalog.tokens);
  const choice = (n) => ({
    value: {
      Variant: {
        attributes: [],
        members: ["yes", "no", "maybe"]
          .slice(0, n)
          .map((name) => ({
            name,
            attributes: [],
            type: { value: { Int: { bits: 32, isSigned: false } } },
          })),
      },
    },
  });
  const probe = (p, r) => ({
    ...schema,
    actions: { vote: { params: choice(p), result: choice(r) } },
  });
  const old = probe(2, 2);
  assert.equal(compareContracts(old, probe(3, 1)).ok, true);
  assert.equal(compareContracts(old, probe(1, 2)).ok, false);
  assert.equal(compareContracts(old, probe(2, 3)).ok, false);
  const altered = structuredClone(schema);
  altered.database.service[1].indexes = [];
  altered.merkle.proven.access = "public";
  const results = compareContracts(schema, altered, {
    methods: [],
    tables: ["service.1"],
    events: ["merkle.proven"],
  });
  assert.equal(results.ok, false);
  assert.ok(results.issues.some((i) => i.path.startsWith("service.1")));
  assert.ok(results.issues.some((i) => i.path === "merkle.proven"));
});

test("wallet queries check the reviewed plugin separately from the node", async () => {
  const report = await checkDependencies(tickets, {
    target: {
      ...target(catalog),
      plugin: async () => encode("changed"),
      querySchema: () => {
        throw Error("wrong endpoint");
      },
    },
  });
  const row = report.rows.find((r) => r.account === "tokens");
  assert.equal(row.status, "unverified");
  assert.match(row.issues[0].reason, /Changed client plugin/);
  const broken = new Map(tickets);
  const lock = readLock(broken);
  lock.interfaces.tokens.liveQueries = ["{ madeUp }"];
  writeLock(broken, lock);
  await assert.rejects(resolveInterfaces(broken), /madeUp/);
});

test("source libraries are snapshotted, checked for cycles and confined to source inputs", async () => {
  const source = new Map([
    ["library.json", pack({ name: "dates" })],
    ["src/lib.rs", encode("pub fn day()->u32{1}")],
    ["include/dates.hpp", encode("#pragma once")],
  ]);
  const app = await vendorLibrary(draft, source, "publisher");
  assert.equal((await libraryPlan(app)).get("dates").publisher, "publisher");
  const changed = new Map(app).set(
    "libraries/dates/src/lib.rs",
    encode("fn other(){}"),
  );
  await assert.rejects(libraryPlan(changed), /Modified vendored/);
  const local = new Map(app);
  local.delete("dependencies.lock");
  local.set("libraries/dates/library.json", pack({ dependencies: ["dates"] }));
  await assert.rejects(libraryPlan(local), /cycle/);
  await assert.rejects(
    vendorLibrary(
      draft,
      new Map(source).set("build.rs", encode("")),
      "publisher",
    ),
    /Unsupported/,
  );
  await assert.rejects(
    vendorLibrary(
      draft,
      new Map(source).set("include/../bad.hpp", encode("")),
      "publisher",
    ),
    /path/i,
  );
});

test("publication binds dependencies to the exact reviewed module and checks network drift again", async t => {
  const files = await pin();
  const { imports } = await resolveInterfaces(files);
  const code = encode("module");
  const release = new Map([...files].map(([p, b]) => ["source/" + p, b]));
  release.set("site/demo.wasm", code);
  release.set("psibase.json", pack({ account: "demo" }));
  release.set(
    "profile.json",
    pack({ name: "Demo", summary: "Example", category: "tools" }),
  );
  release.set(
    "interfaces/imports.json",
    pack({
      format: 1,
      interfaces: imports,
      modules: { "site/demo.wasm": await sha256(code) },
      libraries: {},
    }),
  );
  const first = await checkReleaseDependencies(
    release,
    null,
    null,
    target(catalog),
  );
  const changed = structuredClone(catalog);
  delete changed.tokens.actions.freeze;
  await assert.rejects(
    checkReleaseDependencies(release, null, first, target(changed)),
    /changed during upload/,
  );
  const network = "https://apps.example";
  let reads = 0;
  t.mock.method(globalThis, "fetch", async () =>
    Response.json((reads++ ? changed : catalog).tokens),
  );
  const reviewed = await checkReleaseDependencies(release, network);
  assert.equal(reviewed, first);
  await assert.rejects(
    checkReleaseDependencies(release, network, reviewed),
    /changed during upload/,
  );
  assert.equal(reads, 2);
  release.set("site/demo.wasm", encode("replaced"));
  let calls = 0;
  const plugin = {
    state: () => ({ user: "demo" }),
    callAs: async () => {
      calls++;
    },
  };
  await assert.rejects(
    publishWithHome(
      plugin,
      { files: release, hash: await fingerprint(release), account: "demo" },
      { current: () => true },
    ),
    /Changed module/,
  );
  assert.equal(calls, 0);
});
