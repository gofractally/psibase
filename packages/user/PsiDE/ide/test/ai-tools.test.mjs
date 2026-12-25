import test from "node:test";
import assert from "node:assert/strict";
import { agentTools, functionReply } from "../ai-tools.mjs";
import {
  applyPatch,
  projectTool,
  manageDependencies,
} from "../ai-workspace.mjs";
import { createProject } from "../project.mjs";
import { checkTypes } from "../typecheck.mjs";

const enc = (s) => new TextEncoder().encode(s);
const tree = new Map([
  ["services/demo.rs", enc("mod demo;\nbuy();\n// End\n")],
  ["ui/view.ts", enc("const a=1;\r\nconst b=2;\r\n")],
  ["tests/ui.json", enc("[]")],
  ["README.md", enc("Example\n")],
  [".env", enc("dummy")],
  ["secret.txt", enc("hidden")],
]);
const run = (cmd, workdir) =>
  projectTool(tree, { tool: "exec_command", cmd, workdir });
test("agent tools use bounded snapshot commands and read numbered lines", async () => {
  assert.equal(
    (await run("rg -n 'buy|sell' -g '*.rs' | head -n 1")).output,
    "services/demo.rs:2:buy();\n",
  );
  assert.equal(
    (await run("cat demo.rs | nl -ba | sed -n '2p'", "services")).output,
    "2\tbuy();\n",
  );
  assert.equal((await run("rg --files -g '*.rs' | wc -l")).output, "1\n");
  assert.equal(
    (await run("find . -type f -name '*.ts'")).output,
    "ui/view.ts\n",
  );
  assert.equal((await run("grep -F 'buy();' services")).exit_code, 0);
  assert.equal((await run("rg -w sold")).exit_code, 1);
  assert.equal(
    projectTool(tree, {
      tool: "read_file",
      path: "services/demo.rs",
      line: 2,
      lines: 1,
    }).output,
    "2  buy();",
  );
});
test("commands never invoke shell, write files or inspect host and credentials", async () => {
  for (const cmd of [
    "cat /etc/hosts",
    "cat ../README.md",
    "cat .env",
    "cat secret.txt",
    "curl localhost",
    "ls && cat README.md",
    "ls >file",
    "ls | sh",
    "git push",
    "node -e 0",
    "git config --list",
    "cat $(pwd)",
    "rg '.*'",
  ]) {
    await assert.rejects(run(cmd), undefined, cmd);
  }
  assert.doesNotMatch((await run("rg --files")).output, /secret|\.env/);
  assert.equal((await run("rg hidden")).exit_code, 1);
});
test("patches are atomic, exact and preserve the baseline policy", () => {
  const patch = (body) => "*** Begin Patch\n" + body + "\n*** End Patch";
  const next = applyPatch(
    tree,
    patch(
      [
        "*** Update File: ui/view.ts",
        "*** Move to: ui/main.ts",
        "@@",
        " const a=1;",
        "-const b=2;",
        "+const b=3;",
        "*** Delete File: README.md",
        "*** Add File: README.txt",
        "+Hello",
      ].join("\n"),
    ),
  );
  assert(!next.has("ui/view.ts") && !next.has("README.md"));
  assert.equal(
    new TextDecoder().decode(next.get("ui/main.ts")),
    "const a=1;\r\nconst b=3;\r\n",
  );
  for (const bad of [
    "*** Update File: ui/view.ts\n@@\n-missing\n+no",
    "*** Delete File: tests/ui.json",
    "*** Add File: schema/out.json\n+{}",
    "*** Add File: deps/tokens/contract.json\n+{}",
    "*** Delete File: README.md\n*** Add File: ../leak.txt\n+bad",
  ])
    assert.throws(() => applyPatch(tree, patch(bad)));
  assert(tree.has("README.md") && tree.has("ui/view.ts"));
});
test("native calls cannot override the tool name or add unrecognized arguments", () => {
  assert.equal(agentTools.filter((t) => t.name === "exec_command").length, 1);
  assert.deepEqual(JSON.parse(functionReply("exec_command", '{"cmd":"pwd"}')), {
    tool: "exec_command",
    cmd: "pwd",
  });
  for (const bad of [
    "{}",
    "[]",
    "null",
    '{"cmd":"pwd","tool":"write"}',
    '{"cmd":"pwd","network":"x"}',
  ])
    assert.equal(functionReply("exec_command", bad), undefined);
  assert.equal(functionReply("publish", "{}"), undefined);
});
test("agent dependencies pin and inspect generated interfaces as draft edits", async () => {
  const project = await createProject("demo", "react");
  const add = { action: "add", account: "tokens" };
  await assert.rejects(manageDependencies(project, add, true), /read-only/);
  await assert.rejects(
    manageDependencies(project, { ...add, scope: "checkout" }),
    /draft/,
  );
  const { files } = await manageDependencies(project, add);
  assert(!project.has("deps/tokens/contract.json"));
  assert(files.has("deps/tokens/contract.json"));
  assert.match(
    (await manageDependencies(files, { action: "list" })).message,
    /tokens/,
  );
  for (const language of ["rust", "cpp"]) {
    const bindings = { action: "bindings", account: "tokens", language };
    const list = await manageDependencies(files, bindings, true);
    const path = list.message.split("\n")[0];
    assert(path.startsWith(language + "/"));
    assert(
      (await manageDependencies(files, { ...bindings, path }, true)).message
        .length > 0,
    );
  }
  const updated = await manageDependencies(files, { ...add, action: "update" });
  const removed = await manageDependencies(updated.files, {
    action: "remove",
    account: "tokens",
  });
  assert(!removed.files.has("deps/tokens/contract.json"));
});
test("pinned TypeScript checks snapshots without project execution or host imports", async () => {
  for (const kind of ["react", "cpp", "rust"]) {
    const result = await checkTypes(await createProject("demo", kind));
    assert.equal(result.ok, true, result.message);
  }
  const project = await createProject("demo", "react");
  project.set(
    "ui/broken.ts",
    enc(
      'import fs from "node:fs";\nconst value: string = 42;\nthrow Error("not executed");',
    ),
  );
  const result = await checkTypes(project);
  assert(!result.ok);
  assert.match(result.message, /TS2307.*node:fs/);
  assert.match(result.message, /ui\/broken\.ts:2:\d+ TS2322/);
});

test("agent loops build, inspect outputs, verify, edit and invalidate stale artifacts", async () => {
  const { runAgent, workspaceIndex, agentContext } =
    await import("../ai-workspace.mjs");
  const { inspectDraft } = await import("../ai-check.mjs");
  const { buildWithArtifacts } = await import("../verify.mjs");
  const source = await createProject("demo", "react");
  const index = await workspaceIndex();
  const calls = [
    { tool: "build" },
    { tool: "exec_command", cmd: "rg --files -g '*js'", scope: "artifacts" },
    { tool: "verify" },
    {
      tool: "apply_patch",
      patch:
        "*** Begin Patch\n*** Add File: ui/check.ts\n+export const value = 1;\n*** End Patch",
    },
    { tool: "read_file", scope: "artifacts", path: "site/index.html" },
    { tool: "exec_command", cmd: "tsc --noEmit" },
    { tool: "dependencies", action: "add", account: "tokens" },
    { tool: "dependencies", action: "list" },
    { tool: "finish", message: "Checked" },
  ];
  const progress = [];
  const result = await runAgent({
    tree: source,
    index,
    context: agentContext(source, "check the app and pin tokens", index),
    signal: new AbortController().signal,
    stage() {},
    progress: (msg) => progress.push(msg),
    ask: async () => JSON.stringify(calls.shift()),
    check: async (tree, options) =>
      options
        ? inspectDraft(tree, options)
        : { ok: true, message: "Built", built: await buildWithArtifacts(tree) },
  });
  assert.equal(result.message, "Checked");
  assert.equal(calls.length, 0);
  assert.match(JSON.stringify(result.events), /site\/app\.js/);
  assert.match(
    JSON.stringify(result.events),
    /Build the current draft before reading/,
  );
  assert(result.tree.has("deps/tokens/contract.json"));
  assert(!source.has("deps/tokens/contract.json"));
  assert(progress.some((s) => s.includes("0 diagnostics")));
  assert(progress.some((s) => s.includes("files match the rebuild")));
  const { files } = result.report.built;
  files.set("site/app.js", enc("modified"));
  const mismatch = await inspectDraft(result.tree, {
    verifyDraft: true,
    artifacts: files,
  });
  assert.equal(mismatch.status, "mismatch");
  assert.match(mismatch.message, /site\/app\.js/);
});
