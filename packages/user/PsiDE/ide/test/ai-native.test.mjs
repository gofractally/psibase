import assert from "node:assert/strict";
import test from "node:test";
import {
  agentContext,
  runAgent,
  toolPrompt,
  workspaceIndex,
  manageDependencies,
} from "../ai-workspace.mjs";
import { providerTools, functionReply } from "../ai-tools.mjs";
import { nativeName, configureNative } from "../native-profile.mjs";
import { createAiRelay } from "../ai-relay.mjs";

test("native init offers a pinned empty Rust package without implementation or permissions", async () => {
  for (const name of [
    "alice",
    "a+b",
    "tokens",
    "home",
    "nft",
    "tickets",
    "Bad",
    "../bad",
    "",
  ])
    assert.throws(() => nativeName(name));
  const { project, inputs } = await configureNative("orchard", "Our orchard");
  const settings = JSON.parse(
    new TextDecoder().decode(project.get("pside.json")),
  );
  assert.equal(settings.cargo, "service-v1");
  assert.equal(settings.name, "Our orchard");
  assert.deepEqual(
    settings.components.map((c) => c.account),
    ["orchard", "orchard", "orchard+1", "orchard", "orchard", "orchard"],
  );
  assert.equal(project.size, 8);
  assert(inputs.every((name) => !project.has(name)));
  assert(
    [...project.keys()].every((k) =>
      /Cargo\.toml$|^pside\.(json|lock)$/.test(k),
    ),
  );
});

test("browser tools only accept scoped test actions and keep the authority outside the app", async () => {
  const tree = new Map();
  const index = await workspaceIndex();
  const before = toolPrompt(agentContext(tree, "help", index), []);
  assert(!providerTools(before).some((t) => t.name === "chain"));
  let invoked = 0;
  index.chain = async (files, op) => {
    assert(files.has("pside.json"));
    invoked++;
    return { user: "alice", block: 1, pending: null };
  };
  index.preview = true;
  const context = agentContext(tree, "make an app", index);
  const tools = providerTools(toolPrompt(context, []));
  for (const name of ["native", "chain", "preview"])
    assert(tools.some((t) => t.name === name));
  assert.equal(
    functionReply("chain", '{"action":"approve","id":"id","session":2}', tools),
    undefined,
  );
  assert.equal(
    functionReply("chain", '{"action":"publish"}', tools),
    undefined,
  );
  assert.equal(
    JSON.parse(
      functionReply("chain", '{"action":"switch","user":"bob"}', tools),
    ).user,
    "bob",
  );
  const answers = [
    { tool: "native", action: "init", account: "orchard" },
    { tool: "native", action: "init", account: "replacement" },
    { tool: "chain", action: "status" },
    { tool: "finish", message: "Done" },
  ];
  const r = await runAgent({
    context,
    index,
    tree,
    ask: async () => JSON.stringify(answers.shift()),
    signal: new AbortController().signal,
    progress() {},
    stage() {},
    check: async () => ({ ok: true }),
  });
  assert.equal(invoked, 1);
  assert.match(r.events[1].error, /only on an empty project/);
  const read = (m) =>
    JSON.parse(new TextDecoder().decode(m.get("psibase.json")));
  const old = read(r.tree);
  assert.equal(old.account, "orchard");
  const request = {
    action: "add",
    account: "tokens",
    methods: ["transfer"],
    reason: "Review a transfer in Wallet.",
  };
  const { files } = await manageDependencies(r.tree, request);
  assert.deepEqual(read(files), {
    ...old,
    dependencies: { tokens: { reason: request.reason } },
  });
  assert.deepEqual(read(r.tree), old);
  await assert.rejects(
    () => manageDependencies(r.tree, request, true),
    /read-only/,
  );
});

test("only explicit host grants extend the default session limit", () => {
  const key = "local-unit-test-only";
  assert.equal(createAiRelay("test", key).session().remaining, 12);
  assert.equal(createAiRelay("test", key, 72).session().remaining, 72);
  assert.throws(() => createAiRelay("test", key, 500), /budget/);
});
