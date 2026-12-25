// Exercise a newly built Give service with the pinned Tokens and Transact Wasm.
// Browser worker and CLI use exactly these bytes and transactions. No RPC.
import { execute } from "./sdk/test-chain.mjs";
import { loadSchema, compileQuery, readAnswer } from "./sdk/pql/pql.js";
import { accountNumber } from "./sdk/account-codec.mjs";
import { bytes } from "./sdk/input.mjs";

const encode = new TextEncoder();
const decode = new TextDecoder("utf-8", { fatal: true });
const digits = Array.from({ length: 256 }, (_, i) =>
  i.toString(16).padStart(2, "0"),
);
const hex = (data) => Array.from(data, (b) => digits[b]).join("");
const sha = async (data) =>
  hex(new Uint8Array(await crypto.subtle.digest("SHA-256", data)));

function check(condition, message) {
  if (!condition) throw Error("Give test chain · " + message);
}

// The Tickets kit starts with mint's two-decimal number 1. Give must reject
// that currency. For an independent sandbox ONLY, substitute the canonical
// PSI issuer and four-decimal scale in the starting ledger. Name it using a
// real Tokens transaction below. The SDK file, executable code, service hashes,
// fixture transactions and expected results never change. Hash both fixtures
// so a new kit cannot silently exercise the wrong ledger.
async function psiFixture(kit) {
  const copy = new Uint8Array(kit);
  const start = 3072756;
  const seed = copy.subarray(start, start + 27781);
  check(
    (await sha(seed)) ===
      "c539734a27b19e557dfd51169de912ab9156fe6817328bef75610f9df892181b",
    "The pinned test fixture changed. Review its PSI seed before running.",
  );
  const rows = JSON.parse(decode.decode(seed));
  for (const row of rows) {
    const [db, key, value] = row;
    if (db !== 0) continue;
    // Account numbers are big-endian in keys and little-endian in rows.
    row[1] = key.replaceAll("45d0000000000000", "62f4800000000000");
    row[2] = value.replaceAll("000000000000d045", "000000000080f462");
    // This test harness accepts named transactions only. Give the local
    // http account the same test signer as Alice and Bob. It can then
    // exercise the real give+1 endpoint, whose only caller is http.
    if (key === "0b1f639e7d0000000001003d5e5db000000000") {
      row[2] = row[2].replace(
        /^2c00000000b05d5e3d000028db30843c0b/,
        "2c00000000b05d5e3d00000002f1833c0b",
      );
    }
    if (key === "1fa66af40000000000010000000001") {
      row[2] = row[2].replace(/^520100000002/, "520100000004");
    }
  }
  const updated = encode.encode(
    JSON.stringify(rows, null, 2).replaceAll("\n", "\n  "),
  );
  check(
    updated.length === seed.length &&
      (await sha(updated)) ===
        "5ff593bff691566cc0a84a92470c77f9f1f1ccc652c99eaf82b0822440421536",
    "Unexpected PSI test ledger.",
  );
  seed.set(updated);
  return copy;
}

// PSSZ action arguments for the local service. The runner reads built-in
// actions from the exact schemas associated with the pinned service Wasm.
function le(value, width) {
  const b = new Uint8Array(width);
  const view = new DataView(b.buffer);
  if (width === 8) view.setBigUint64(0, BigInt(value), true);
  else view.setUint32(0, value, true);
  return hex(b);
}
const create = (title = "Garden", story = "Grow vegetables", goal = 5000) => ({
  service: "give",
  method: "create",
  bytes:
    le(16, 4) +
    le(16, 4) +
    le(16 + encode.encode(title).length, 4) +
    le(goal, 8) +
    hex(encode.encode(title + story)),
});
const donate = (amount, campaign = 1) => ({
  service: "give",
  method: "donate",
  bytes: "0c" + le(campaign, 4) + le(amount, 8),
});
const close = (campaign = 1) => ({
  service: "give",
  method: "close",
  bytes: "04" + le(campaign, 4),
});
const own = (account) => ({
  trustee: account,
  beneficiary: account,
  kind: 0,
  tag: "0",
});
const tokens = (method, args) => ({
  service: "tokens",
  method,
  args: { token_id: 1, ...args },
});
const pay = (value, changes = {}) =>
  tokens("transfer", {
    from: own("bob"),
    to: own("alice"),
    amount: { value },
    memo: "Campaign 1",
    flags: 0,
    terms: 0,
    data: "",
    ...changes,
  });

// Run the rebuilt query service as its regular HTTP caller. PSSZ offsets for
// dynamic fields are relative to the start of the fixed section.
function queryCase(raw) {
  const schema = loadSchema(raw);
  const query = compileQuery(
    schema,
    `{
        desk {
            precision
            campaigns { id owner title story goal raised closed }
            receipts { id campaign donor amount }
        }
    }`,
  );
  const fields = [
    "give.psibase.io",
    "POST",
    "/pql",
    "application/octet-stream",
    "",
  ].map((s) => encode.encode(s));
  fields.push(query.request);
  let offset = fields.length * 4;
  const header = fields
    .map((field) => {
      const at = le(offset, 4);
      offset += field.length;
      return at;
    })
    .join("");
  const request = le(24, 4) + header + fields.map(hex).join("");
  const end = le(12 + request.length / 2, 4);
  const action = {
    service: "give+1",
    method: "serveSys",
    bytes:
      le(12, 4) + le(12, 4) + end + end + request + le(accountNumber("bob"), 8),
  };
  function verify(row) {
    check(row.events === 0 && row.changes === 0, "PQL must be read-only.");
    const reply = Uint8Array.from(row.returns[0].match(/../g), (v) =>
      parseInt(v, 16),
    );
    const view = new DataView(reply.buffer);
    check(
      view.getUint32(0, true) === 14 && view.getUint16(4, true) === 200,
      "Expected HTTP 200 for PQL.",
    );
    const body = reply.subarray(
      4 + view.getUint32(10, true),
      4 + view.getUint32(14, true),
    );
    const response = JSON.parse(readAnswer(schema, query, body));
    const desk = response.data?.desk;
    check(
      !response.errors?.length &&
        desk?.precision === 4 &&
        desk.campaigns.length === 2 &&
        desk.receipts.length === 2,
      "PQL returned unexpected precision or record counts.",
    );
    const [books, garden] = desk.campaigns;
    check(
      books.id === 2 &&
        books.title === "Books" &&
        books.closed &&
        books.raised === 0 &&
        garden.id === 1 &&
        garden.title === "Garden" &&
        garden.story === "Grow vegetables" &&
        garden.closed &&
        garden.goal === 5000 &&
        garden.raised === 5000 &&
        desk.campaigns.every(
          (c) => c.owner.value === String(accountNumber("alice")),
        ),
      "PQL balances, ownership or closing status differ.",
    );
    check(
      desk.receipts.every(
        (r, i) =>
          r.id === 2 - i &&
          r.campaign === 1 &&
          r.donor.value === String(accountNumber("bob")) &&
          r.amount === [4000, 1000][i],
      ),
      "PQL receipts disagree with the two settled gifts.",
    );
    return desk;
  }
  return { action, verify };
}

function scenario() {
  const steps = [];
  const expectedBalances = [];
  const submit = (name, as, actions, expect = "ok", returns) =>
    steps.push({ name, as, actions, expect, returns });
  function balances(stage, alice, bob) {
    // Identical read transactions need new Tapos to avoid replay rejection.
    steps.push({ advance: 1 });
    for (const [account, value] of Object.entries({ alice, bob })) {
      submit(
        stage + " · " + account,
        account,
        [tokens("getBalance", { account })],
        "ok",
        ["08" + le(value, 8)],
      );
    }
    expectedBalances.push({ stage, alice, bob });
  }
  submit("Name native PSI", "psi", [tokens("setName", { name: "psi" })]);
  balances("Initial", 10000, 10000);
  submit("Blank title", "alice", [create("  ")], "Check title length");
  submit(
    "UTF-8 title over limit",
    "alice",
    [create("é".repeat(41))],
    "Check title length",
  );
  submit(
    "Story over limit",
    "alice",
    [create("Garden", "x".repeat(2001))],
    "Story is too long",
  );
  submit(
    "Goal below 0.01 PSI",
    "alice",
    [create("Small", "Small", 99)],
    "Goal outside",
  );
  submit(
    "Goal above 1M PSI",
    "alice",
    [create("Large", "Large", 10000000001)],
    "Goal outside",
  );
  submit("Publish for Alice", "alice", [create()], "ok", [le(1, 4)]);
  submit("No accompanying transfer", "bob", [donate(1000)], "Missing matching");
  submit("No self-gifts", "alice", [donate(1000)], "Creators cannot");
  submit("Only the owner can close", "bob", [close()], "Only the creator");
  submit("No zero gift", "bob", [donate(0)], "Check the remaining");
  submit(
    "Payment to a different account",
    "bob",
    [pay(1000, { to: own("psi") }), donate(1000)],
    "Missing matching",
  );
  submit(
    "Payment for a different campaign",
    "bob",
    [pay(1000, { memo: "Campaign 2" }), donate(1000)],
    "Missing matching",
  );
  submit("Underpayment", "bob", [pay(999), donate(1000)], "Missing matching");
  submit(
    "Overfunding",
    "bob",
    [pay(5001), donate(5001)],
    "Check the remaining",
  );
  submit(
    "Cannot count one transfer twice",
    "bob",
    [pay(1000), donate(1000), donate(1000)],
    "Only one donation",
  );
  submit("Creator stops automatic acceptance", "alice", [
    tokens("setState", { state: 0 }),
  ]);
  submit(
    "Waiting payments do not count",
    "bob",
    [pay(1000), donate(1000)],
    "enable automatic",
  );
  submit("Creator resumes automatic acceptance", "alice", [
    tokens("setState", { state: 1 }),
  ]);
  balances("After refused gifts", 10000, 10000);
  submit("Direct 0.1000 PSI payment and receipt", "bob", [
    pay(1000),
    donate(1000),
  ]);
  balances("After first gift", 11000, 9000);
  submit(
    "Respect the live remainder",
    "bob",
    [pay(4001), donate(4001)],
    "Check the remaining",
  );
  submit("Fund the remaining 0.4000 PSI", "bob", [pay(4000), donate(4000)]);
  submit(
    "Automatic close rolls back later payment",
    "bob",
    [pay(1), donate(1)],
    "Campaign closed",
  );
  submit("Second campaign", "alice", [create("Books", "Read together")], "ok", [
    le(2, 4),
  ]);
  submit("Manual close", "alice", [close(2)]);
  submit(
    "Manual close rolls back later payment",
    "bob",
    [pay(100, { memo: "Campaign 2" }), donate(100, 2)],
    "Campaign closed",
  );
  balances("Final", 15000, 5000);
  return { steps, expectedBalances };
}

/** Run the service built from the current project in an isolated sandbox. */
export async function testFunding(outputs, log = () => {}) {
  const install = [];
  for (const account of ["give", "give+1"]) {
    const code = outputs.get("server/" + account + ".wasm");
    check(code?.length, "Missing server/" + account + ".wasm");
    install.push({ account, wasm: hex(code), sha256: await sha(code) });
  }
  const schema = outputs.get("client-plugin/api/node.bin");
  check(schema?.length, "Missing node.bin for PQL.");
  const query = queryCase(schema);
  const run = (kit, steps) =>
    execute(JSON.stringify({ suite: "tickets", install, steps }), () => kit);
  const kit = await bytes("test-chain.wasm");
  const original = await run(kit, [
    {
      name: "Reject unrelated issuer",
      as: "alice",
      actions: [create()],
      expect: "Expected native PSI",
    },
  ]);
  check(original.ok, original.error || "An unrelated token was accepted.");
  const { steps, expectedBalances } = scenario();
  steps.push({
    name: "Read campaigns and receipts using PQL",
    as: "http",
    actions: [query.action],
    expect: "ok",
  });
  log(
    "Testing your rebuilt Give service and PQL with local Tokens and Transact",
  );
  const report = await run(await psiFixture(kit), steps);
  check(
    report.ok,
    (report.results.at(-1)?.name ?? "sandbox") + " · " + report.error,
  );
  const desk = query.verify(report.results.at(-1));
  const cases = [...original.results, ...report.results].filter(
    (r) => r.actor !== "local",
  );
  const refused = cases.filter((r) => r.refused);
  for (const row of refused)
    check(row.changes === 0 && row.events === 0, row.name + " left changes");
  const gifts = cases.filter((r) => r.returns?.length === 2);
  check(
    gifts.length === 2 && gifts.every((g, i) => g.returns[1] === le(i + 1, 4)),
    "Expected consecutive receipt IDs 1 and 2.",
  );
  const actions = 1 + steps.reduce((n, s) => n + (s.actions?.length || 0), 0);
  const checks = cases.length;
  log(
    checks +
      " service checks passed · " +
      refused.length +
      " refused · two PSI gifts confirmed by PQL",
  );
  return {
    ok: true,
    actions,
    checks,
    refused: refused.length,
    balances: expectedBalances,
    desk,
    original,
    report,
  };
}
