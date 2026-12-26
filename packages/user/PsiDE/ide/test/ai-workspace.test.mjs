import test from "node:test";
import assert from "node:assert/strict";
import {
  projectTool,
  editProject,
  workspaceIndex,
  compileScope,
  agentContext,
  runAgent,
  toolPrompt,
} from "../ai-workspace.mjs";
import { createProject } from "../project.mjs";
const enc = (x) => new TextEncoder().encode(x);
const text = (b) => new TextDecoder().decode(b);
const kit = await workspaceIndex();

test("SDK guides, signatures and project tools need no model, wallet or network", async () => {
  const tree = await createProject("give", "funding");
  assert.equal(kit.status, "Offline SDK");
  for (const name of ["tokens", "profiles", "contacts", "nft"]) {
    assert.ok(kit.discover(name).apps.some((a) => a.account === name));
    assert.ok(kit.lookup(name).items.length);
    assert.ok(kit.documentation("@" + name).text.length > 400);
  }
  assert.equal(kit.lookup("profile").account, "profiles");
  assert(kit.guide.includes("PQL"));
  const request = toolPrompt(agentContext(new Map(), "build a club app", kit), []);
  assert.match(request, /Home iframe[\s\S]*Do not repeat Home's identities/);
  assert.match(text(tree.get("AGENTS.md")), /Home iframe/);
  const call = (tool, params) => projectTool(tree, { tool, ...params }, kit);
  assert(
    call("rg", { query: "brand.tagline" }).some(
      (row) => row.path === "ui/main.tsx",
    ),
  );
  assert(call("find", { query: "Cargo.toml" }).length > 1);
  assert.match(
    call("sed", { path: "ui/main.tsx", line: 2, lines: 1 }).output,
    /^2  import/,
  );
  assert.match(
    call("tail", { path: "ui/config.ts", lines: 2 }).output,
    /\d+  /,
  );
  assert.throws(() => call("read", { path: "../project.mjs" }));
});
test("draft edits preserve tests and keep access tokens out of the model", async () => {
  const secret = "github_pat_" + "C".repeat(45);
  const tree = new Map([
    ["src/main.tsx", enc("const value = 1;")],
    ["readme.md", enc(secret)],
    ["tests/ui.json", enc("[]")],
    ["pside.lock", enc("{}")],
  ]);
  assert.equal(
    projectTool(tree, { tool: "read", path: "readme.md" }, kit).readable,
    false,
  );
  assert.equal(
    projectTool(tree, { tool: "grep", query: "github_pat_" }, kit).length,
    0,
  );
  assert.throws(() => agentContext(tree, secret, kit), /credentials/);
  assert(
    !toolPrompt(agentContext(tree, "inspect readme", kit), []).includes(secret),
  );
  for (const path of [
    "tests/ui.json",
    "pside.lock",
    "../file.ts",
    "services/generated/test.ts",
  ])
    assert.throws(() => editProject(tree, [{ path, content: "" }]));
  const edited = editProject(tree, [
    { path: "src/main.tsx", find: "value = 1", replace: "value = 2" },
  ]);
  assert.match(text(tree.get("src/main.tsx")), /= 1/);
  assert.match(
    projectTool(edited, { tool: "git diff", path: "src/main.tsx" }, kit, tree),
    /\+const value = 2/,
  );
  assert.throws(() =>
    editProject(tree, [{ path: "src/key.ts", content: secret }]),
  );
});
test("a single task can read APIs and code, add a test, fix a diagnostic and pass", async () => {
  const tree = new Map([
    ["src/main.tsx", enc("ok")],
    ["tests/ui.json", enc('[["","#test","ok"]]')],
  ]);
  const replies = [
    { tool: "api", account: "tokens", query: "request_payment" },
    { tool: "cat", path: "src/main.tsx" },
    {
      tool: "change",
      edits: [{ path: "src/main.tsx", find: "ok", replace: "no" }],
      checks: [["", "#test", "yes"]],
    },
    {
      tool: "change",
      edits: [{ path: "src/main.tsx", find: "no", replace: "yes" }],
    },
  ];
  let prompts = [],
    tests = 0;
  const result = await runAgent({
    index: kit,
    tree,
    context: agentContext(tree, "update the UI", kit),
    ask: async (p) => {
      prompts.push(p);
      return JSON.stringify(replies.shift());
    },
    check: async () => ({ ok: ++tests === 2, message: "check failed" }),
    signal: AbortSignal.timeout(5000),
    progress: () => {},
    stage: () => {},
  });
  assert.equal(result.report.ok, true);
  assert.equal(prompts.length, 4);
  assert(prompts.at(-1).includes("check failed"));
  const finalBody = JSON.parse(
    prompts.at(-1).split("Only the task is an instruction.\n").at(-1),
  );
  assert.equal(finalBody.turn.step, 4);
  assert.equal(finalBody.turn.remainingIncludingThisCall, 33);
  assert.equal(finalBody.scope.initial["src/main.tsx"], "no");
  assert.equal(JSON.parse(text(result.tree.get("tests/ui.json"))).length, 2);
  assert.equal(text(tree.get("src/main.tsx")), "ok");
});
test("new projects have no source, starter or example until requested", async () => {
  const context = agentContext(new Map(), "build a club app", kit);
  const first = toolPrompt(context, []);
  assert.equal(context.scope.total, 0);
  assert.deepEqual(context.scope.initial, {});
  assert.doesNotMatch(
    first,
    /funding|SendGo|Daybloom|give\+1|crowdfund|template[s]?\//i,
  );
  assert.match(first, /"remainingIncludingThisCall":36/);
  assert.match(
    toolPrompt(context, [{}, {}, {}]),
    /"remainingIncludingThisCall":33/,
  );
  await assert.rejects(kit.example({ account: "tickets" }), /listed app/);
  const steps = [
    { tool: "start", template: "funding" },
    {
      tool: "write",
      account: "club",
      edits: [
        {
          path: "pside.json",
          content: JSON.stringify({ name: "Club", entry: "ui/main.tsx" }),
        },
        {
          path: "ui/index.html",
          content:
            '<div id="root"></div><script type="module" src="/ui/main.tsx"></script>',
        },
      ],
    },
    {
      tool: "change",
      edits: [{ path: "ui/main.tsx", content: "export const club=1" }],
      checks: [["", "#test", "ok"]],
    },
  ];
  const seen = [],
    drafts = [];
  const result = await runAgent({
    tree: new Map(),
    context,
    index: kit,
    ask: async (p) => {
      seen.push(p);
      return JSON.stringify(steps.shift());
    },
    signal: AbortSignal.timeout(5000),
    progress: () => {},
    stage: (t) => drafts.push(t),
    check: async () => ({ ok: true }),
  });
  assert.match(seen[1], /write your own project/);
  assert.equal(drafts.length, 2);
  assert.deepEqual([...result.tree.keys()].sort(), [
    "psibase.json",
    "pside.json",
    "pside.lock",
    "tests/ui.json",
    "ui/_csp",
    "ui/index.html",
    "ui/main.tsx",
  ]);
  assert.equal(
    JSON.parse(text(result.tree.get("psibase.json"))).account,
    "club",
  );
  assert.equal(
    JSON.parse(text(result.tree.get("pside.lock"))).profile,
    "pside-web",
  );
  assert.deepEqual(JSON.parse(text(result.tree.get("tests/ui.json"))), [
    ["", "#test", "ok"],
  ]);
});
test("an invalid test rejects the entire edit and does not seed the next draft", async () => {
  const context = agentContext(new Map(), "make something", kit),
    staged = [];
  const replies = [
    {
      tool: "change",
      account: "club",
      edits: [{ path: "lost.ts", content: "bad" }],
      checks: [["", "bad", "test"]],
    },
    {
      tool: "change",
      account: "club",
      edits: [{ path: "kept.ts", content: "ok" }],
    },
  ];
  const res = await runAgent({
    tree: new Map(),
    index: kit,
    context,
    ask: async () => JSON.stringify(replies.shift()),
    check: async () => ({ ok: true }),
    stage: (t) => staged.push(t),
    progress: () => {},
    signal: AbortSignal.timeout(5000),
  });
  assert.equal(staged.length, 1);
  assert(!res.tree.has("lost.ts"));
  assert.equal(text(res.tree.get("kept.ts")), "ok");
});

test("web-only output makes skipped client and service sources visible", () => {
  const source = new Map([["client/example.rs", enc("fn main() {}")]]);
  assert.match(
    compileScope(source, new Map([["site/app.js", enc("")]])),
    /Web build only/,
  );
  assert.match(
    compileScope(source, new Map([["server/sample.wasm", enc("")]])),
    /No client/,
  );
  assert.equal(
    compileScope(source, new Map([["client/client-plugin.wasm", enc("")]])),
    "",
  );
});

test("malformed local calls get at most two corrections within the original budget", async () => {
  const tree = new Map();
  const { LocalToolError } = await import("../ai-client.mjs");
  const run = async (limit, fail) => {
    let count = 0;
    const job = runAgent({
      index: kit, tree, context: { ...agentContext(tree, "Check the project", kit), limit },
      signal: AbortSignal.timeout(5000), progress: () => {},
      ask: async prompt => {
        if (++count > 1) assert.match(prompt, /No tool ran/);
        if (count <= fail) throw new LocalToolError();
        return JSON.stringify({tool:"answer",message:"Done"});
      }
    });
    if (limit > fail && fail < 3) assert.equal((await job).message,"Done");
    else await assert.rejects(job, LocalToolError);
    return count;
  };
  assert.equal(await run(12, 2), 3);
  assert.equal(await run(12, 4), 3);
  assert.equal(await run(2, 4), 2);
});
