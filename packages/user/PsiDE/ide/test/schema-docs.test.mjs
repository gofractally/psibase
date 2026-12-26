import assert from "node:assert/strict";
import { test } from "node:test";
import { readFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { generateDocs, readDocs } from "../schema-docs.mjs";

const encode = (text) => new TextEncoder().encode(text);
const json = (value) => encode(JSON.stringify(value));
const decode = (bytes) => JSON.parse(new TextDecoder().decode(bytes));
const ref = (type) => ({ value: { Type: { type } } });
const int = (bits, isSigned = false) => ({
  value: { Int: { bits, isSigned } },
});
const record = (fields) => ({
  value: {
    Object: {
      members: Object.entries(fields).map(([name, type]) => ({ name, type })),
    },
  },
});

// A minimal Psio ABI shaped like Tokens. Anonymous references are deliberate:
// descriptions must bind to the compiled wire types, never to Rust/C++ syntax.
function abi(state = int(8)) {
  return {
    schema: {
      service: "tokens",
      types: {
        types: [
          { name: "@state", type: state },
          {
            name: "@args",
            type: record({ token_id: int(32), state: ref("@state") }),
          },
          { name: "Address", type: record({ trustee: int(64), kind: int(8) }) },
        ],
      },
      actions: {
        setState: { params: ref("@args") },
        setDefault: { params: record({ state: int(8) }) },
      },
    },
  };
}
const schema = json(abi());
const docs = `Choose a deposit policy.
@action setState
@param state How to handle deposits.
@label state DepositPolicy
@value state 2 Reject Refuse the deposit.
@value state 0 Ask Wait for approval.
@value state 1 Accept Accept automatically.
@param token_id Payment token.
@auth The receiver.
@emits StateSet
@return The previous policy.
@example setState(42, 0)`;
const address = `@type Address
@brief Where a deposit is held.
@field kind Address kind.
@label kind AddressKind
@field trustee Account holding the deposit.`;

function source(text, language = "rust") {
  const lines = text.split("\n");
  if (language === "cpp")
    return {
      language,
      path: "services/tokens.cpp",
      data: encode(
        "/**\n" + lines.map((s) => " * " + s).join("\n") + "\n */\n",
      ),
    };
  return {
    language,
    path: "services/tokens.rs",
    data: encode(lines.map((s) => "/// " + s).join("\n") + "\n"),
  };
}
function withoutOrigins(record) {
  const copy = structuredClone(record);
  for (const group of [copy.actions, copy.types])
    for (const row of Object.values(group)) delete row.origin;
  return copy;
}

test("Rust and C++ setState and Address docs preserve the ABI and produce the same named enum", async () => {
  const generated = [];
  for (const language of ["rust", "cpp"]) {
    const inputs = [source(docs, language), source(address, language)];
    const bytes = await generateDocs(schema, inputs);
    assert.deepEqual(
      await generateDocs(schema, inputs.slice().reverse()),
      bytes,
    );
    const doc = await readDocs(bytes, schema);
    assert.equal(doc.service, "tokens");
    assert.equal(doc.format, "psibase.api-docs");
    assert.equal(doc.version, 1);
    assert.equal(
      doc.schemaSha256,
      createHash("sha256").update(schema).digest("hex"),
    );
    assert.deepEqual(doc.enums, {
      DepositPolicy: {
        type: "u8",
        values: [
          { value: "0", name: "Ask", description: "Wait for approval." },
          { value: "1", name: "Accept", description: "Accept automatically." },
          { value: "2", name: "Reject", description: "Refuse the deposit." },
        ],
      },
    });
    const action = doc.actions.setState;
    assert.equal(
      action.origin,
      inputs[0].path + (language === "cpp" ? "#L3" : "#L2"),
    );
    assert.equal(action.description, "Choose a deposit policy.");
    assert.equal(action.auth, "The receiver.");
    assert.equal(action.emits, "StateSet");
    assert.equal(action.returns, "The previous policy.");
    assert.equal(action.example, "setState(42, 0)");
    assert.deepEqual(action.params, [
      { name: "token_id", type: "u32", description: "Payment token." },
      {
        name: "state",
        type: "u8",
        label: "DepositPolicy",
        enum: "DepositPolicy",
        description: "How to handle deposits.",
      },
    ]);
    assert.equal(doc.types.Address.description, "Where a deposit is held.");
    assert.deepEqual(doc.types.Address.params, [
      {
        name: "trustee",
        type: "u64",
        description: "Account holding the deposit.",
      },
      {
        name: "kind",
        type: "u8",
        label: "AddressKind",
        description: "Address kind.",
      },
    ]);
    generated.push(withoutOrigins(doc));
  }
  assert.deepEqual(generated[0], generated[1]);
});

test("misspelled symbols, fields, omitted parameters and duplicate bindings are rejected", async () => {
  for (const [bad, why] of [
    [docs.replace("setState", "setstate"), /tokens.setstate is absent/],
    [docs.replace("token_id", "tokenId"), /has no field named tokenId/],
    [address.replace("Address", "Addres"), /tokens.Addres is absent/],
    [address.replace("trustee", "trustee_id"), /has no field named trustee_id/],
    [
      docs.replace("@param token_id Payment token.", ""),
      /needs @param token_id/,
    ],
  ])
    await assert.rejects(generateDocs(schema, [source(bad)]), why);
  await assert.rejects(
    generateDocs(schema, [source(docs), source(docs, "cpp")]),
    /documented twice/,
  );
  const drifted = abi();
  drifted.schema.types.types[1].type.value.Object.members.push({
    name: "limit",
    type: int(32),
  });
  await assert.rejects(
    generateDocs(json(drifted), [source(docs)]),
    /needs @param limit/,
  );
});

test("only the service's own API notes can be published and unknown local targets fail", async () => {
  const notes = new Map([
    [
      "docs/api/other/actions/Service/setState.md",
      encode("Private project note"),
    ],
  ]);
  assert.equal(await generateDocs(schema, [], notes), undefined);
  notes.set(
    "docs/api/tokens/actions/Service/setState.md",
    encode("**Policy**"),
  );
  notes.set("docs/api/tokens/types/Address.md", encode("A destination."));
  const doc = decode(await generateDocs(schema, [source(docs)], notes));
  assert.equal(doc.actions.setState.documentation, "**Policy**");
  assert.equal(doc.types.Address.documentation, "A destination.");
  assert.equal(doc.actions.setState.params[1].enum, "DepositPolicy");
  notes.set("docs/api/tokens/types/Missing.md", encode("No type"));
  await assert.rejects(generateDocs(schema, [], notes), /Missing.md is absent/);
});

test("readDocs requires the exact service, format, version and original ABI bytes", async () => {
  const bytes = await generateDocs(schema, [source(docs)]);
  const original = decode(bytes);
  for (const changed of [
    { version: 2 },
    { format: "other" },
    { service: "other" },
    { schemaSha256: "0".repeat(64) },
  ])
    await assert.rejects(
      readDocs(json({ ...original, ...changed }), schema),
      /Unsupported|does not match/,
    );
  await assert.rejects(readDocs(bytes, json(abi(int(16)))), /does not match/);
  await assert.rejects(
    readDocs(bytes, encode(JSON.stringify(abi(), null, 2))),
    /does not match/,
  );
});

test("runtime enums require an integer field and a label and cannot shadow an ABI type", async () => {
  await assert.rejects(
    generateDocs(schema, [
      source(docs.replace("@label state DepositPolicy", "")),
    ]),
    /provide @label/,
  );
  await assert.rejects(
    generateDocs(schema, [source(docs.replace("DepositPolicy", "Address"))]),
    /conflicts with ABI type/,
  );
  await assert.rejects(
    generateDocs(json(abi({ value: { Custom: { id: "utf8" } } })), [
      source(docs),
    ]),
    /requires an integer/,
  );
  for (const entry of [
    "@value state 0 Other Same number.",
    "@value state 3 Reject Same name.",
  ])
    await assert.rejects(
      generateDocs(schema, [source(docs + "\n" + entry)]),
      /duplicate value/,
    );
});

test("reusing a runtime enum requires identical wire type, symbols and descriptions", async () => {
  const other = docs
    .replace("setState", "setDefault")
    .replace("@param token_id Payment token.", "");
  const both = [source(docs), source(other, "cpp")];
  const doc = decode(await generateDocs(schema, both));
  assert.deepEqual(Object.keys(doc.enums), ["DepositPolicy"]);
  assert.equal(doc.actions.setDefault.params[0].enum, "DepositPolicy");
  await assert.rejects(
    generateDocs(json(abi(int(16))), both),
    /conflicting definitions/,
  );
  for (const edited of [
    other.replace("Accept automatically.", "Accept by default."),
    other.replace("2 Reject", "2 Deny"),
    other.replace("2 Reject", "3 Reject"),
  ])
    await assert.rejects(
      generateDocs(schema, [source(docs), source(edited)]),
      /conflicting definitions/,
    );
});

test("signed and unsigned enum bounds are checked without narrowing 128-bit values", async () => {
  for (const signed of [false, true])
    for (const bits of [8, 16, 32, 64, 128]) {
      const end = 1n << BigInt(bits - (signed ? 1 : 0)),
        first = signed ? -end : 0n;
      const wire = json(abi(int(bits, signed)));
      const generate = (lo, hi) =>
        generateDocs(wire, [
          source(`@action setState
@param token_id ID
@param state Code
@label state Bounds
@value state ${hi} Last Last code
@value state ${lo} First First code`),
        ]);
      const valid = decode(await generate(first, end - 1n));
      assert.deepEqual(
        valid.enums.Bounds.values.map((v) => v.value),
        [String(first), String(end - 1n)],
      );
      await assert.rejects(generate(first - 1n, end - 1n), /outside/);
      await assert.rejects(generate(first, end), /outside/);
    }
});

test("actual Tickets Rust and C++ sidecars match exactly except source locations", async () => {
  const root = new URL("../examples/tickets/", import.meta.url);
  const manifest = decode(await readFile(new URL("pside.json", root)));
  const schemaBytes = await readFile(
    new URL("./native-ticket-reference/schema/tickets.json", import.meta.url),
  );
  const reports = [];
  for (const implementation of ["rust", "cpp"]) {
    const parts = manifest.components.filter(
      (p) =>
        p.account === "tickets" &&
        (p.role === "types" ||
          (p.role === "service" && p.language === implementation)),
    );
    const sources = await Promise.all(
      parts.map(async (p) => ({
        path: p.source,
        language: p.language,
        data: await readFile(new URL(p.source, root)),
      })),
    );
    const bytes = await generateDocs(schemaBytes, sources);
    const report = await readDocs(bytes, schemaBytes);
    assert.deepEqual(
      Object.keys(report.actions),
      Object.keys(decode(schemaBytes).schema.actions).sort(),
    );
    for (const action of Object.values(report.actions)) {
      assert.match(
        action.origin,
        implementation === "rust"
          ? /^services\/tickets\.rs#L\d+$/
          : /^services\/tickets\.cpp#L\d+$/,
      );
      assert(action.description);
    }
    assert.equal(
      report.actions.consume.params.find((p) => p.name === "issued").label,
      "UnixSeconds",
    );
    reports.push(withoutOrigins(report));
  }
  assert.deepEqual(reports[0], reports[1]);
});
