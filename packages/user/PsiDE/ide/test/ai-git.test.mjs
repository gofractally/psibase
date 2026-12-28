import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtemp, rm, readFile, writeFile, access } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  checkout,
  checkoutGit,
  commit,
  createBranch,
  switchBranch,
} from "../git.mjs";
import {
  draftGit,
  runAgent,
  workspaceIndex,
  agentContext,
  editProject,
} from "../ai-workspace.mjs";
import { loadLocalGit, saveLocalGit } from "../ai-git-cli.mjs";
import { main } from "../ai-cli.mjs";
import { createTree, readTree } from "../host.mjs";

const text = (b) => new TextDecoder().decode(b);
const bytes = (s) => new TextEncoder().encode(s);
const initial = () =>
  new Map([
    ["pside.json", bytes('{"name":"Demo","entry":"ui/main.tsx"}')],
    ["ui/main.tsx", bytes("export const title='initial';\n")],
    ["ui/style.css", bytes("main{display:block}")],
    ["guide.md", bytes("Demo\n".repeat(350))],
  ]);
async function setup() {
  const tree = initial();
  tree.set(".gitignore", bytes("local\n"));
  let repo = await commit(tree, null, "Original", "Sam", 1700000000, {
    full: true,
  });
  const tip = new Map(tree);
  tip.set("ui/main.tsx", bytes("export const title='feature';\n"));
  tip.delete("ui/style.css");
  tip.set("guide.md", bytes("New version\n" + "Demo\n".repeat(350)));
  repo = await commit(
    tip,
    createBranch(repo, "feature/titles"),
    "Feature",
    "Sky",
    1700000010,
    { full: true },
  );
  return switchBranch(repo, "main");
}
test("agent history, status, two-revision patches, deletion and clean switch use local snapshots", async () => {
  const repo = await setup(),
    source = await checkout(repo),
    git = draftGit(source, repo);
  const read = (tool, options = {}) => git.read(source, { tool, ...options });
  assert.equal((await read("git status")).total, 0);
  assert.equal((await read("git branches")).total, 2);
  const log = await read("git log", { ref: "feature/titles" });
  assert.equal(log.length, 2);
  assert.equal(
    (
      await read("git show", {
        ref: log[0].oid.slice(0, 8),
        path: "ui/main.tsx",
      })
    ).text,
    "export const title='feature';\n",
  );
  assert.match(
    (
      await read("git diff", {
        from: "main",
        to: "feature/titles",
        path: "ui/main.tsx",
      })
    ).patch,
    /\+export.*feature/,
  );
  assert.match(
    (await read("git diff", { to: "feature/titles", path: "ui/style.css" }))
      .patch,
    /-main/,
  );
  await assert.rejects(read("git show", { path: ".git/config" }));
  await assert.rejects(read("git log", { ref: "HEAD~2" }));
  await assert.rejects(read("git show", { ref: "main", scope: "checkout" }));
  const { tree } = await git.write(source, {
    tool: "git switch",
    name: "feature/titles",
  });
  assert.equal(tree.has("ui/style.css"), false);
  assert.equal(git.repo.branch, "feature/titles");
  assert.equal(repo.branch, "main");
  assert.equal(git.session().head, log[0].oid);
});

test("commit only draft edits while keeping untracked, deleted, modified and hidden user files", async () => {
  const repo = await setup(),
    source = await checkout(repo);
  source.set("ui/main.tsx", bytes("user edit"));
  source.set("notes.md", bytes("untracked"));
  source.delete("guide.md");
  const git = draftGit(source, repo);
  const changes = await git.read(source, { tool: "git status" });
  assert.deepEqual(
    changes.changes.map((c) => c.status),
    ["deleted", "added", "modified"],
  );
  assert.match(
    (await git.read(source, { tool: "git diff", path: "ui/main.tsx" })).patch,
    /\+user edit/,
  );
  await assert.rejects(
    git.write(source, { tool: "git switch", name: "feature/titles" }),
    /Uncommitted/,
  );
  await git.write(source, { tool: "git branch", name: "fix/title" });
  const next = editProject(source, [
    { path: "ui/main.tsx", find: "edit", replace: "edit plus assistant" },
    { path: "ui/style.css", find: "block", replace: "grid" },
  ]);
  git.record(source, next);
  await assert.rejects(
    git.write(next, {
      tool: "git commit",
      paths: ["ui/main.tsx"],
      message: "Unsafe",
    }),
    /user edits/,
  );
  await assert.rejects(
    git.write(next, {
      tool: "git commit",
      scope: "checkout",
      message: "outside",
    }),
  );
  const result = await git.write(next, {
    tool: "git commit",
    message: "Use grid",
  });
  assert.equal(result.result.files, 1);
  assert.equal(result.result.uncommitted, 3);
  assert.equal(git.repo.history[0].author, "PsiDE Assistant");
  const { files } = await checkoutGit(git.repo);
  assert.equal(text(files.get("ui/style.css")), "main{display:grid}");
  assert.match(text(files.get("ui/main.tsx")), /initial/);
  assert(
    files.has("guide.md") && files.has(".gitignore") && !files.has("notes.md"),
  );
  assert.equal(
    text(result.tree.get("ui/main.tsx")),
    "user edit plus assistant",
  );
  assert.equal(git.repo.branches.get("main"), repo.head);
  assert.equal(repo.branches.size, 2);
});
test("secret-bearing historical content and commit metadata stay out of tool results", async () => {
  const secret = "github_pat_" + "xx".repeat(22);
  const source = initial();
  source.set("guide.md", bytes(secret));
  const old = await commit(source, null, "Accidental " + secret, "Sam");
  const repo = await commit(initial(), old, "Remove sensitive data", "Sam");
  const git = draftGit(initial(), {
    ...repo,
    tracking: new Map(),
    upstreams: new Map(),
    origin: "example/app",
  });
  for (const key of ["tracking", "upstreams", "origin"])
    assert(!Object.hasOwn(git.repo, key));
  await assert.rejects(
    git.write(initial(), { tool: "git branch", name: "old", ref: old.head }),
    /sensitive/,
  );
  for (const a of [
    { tool: "git log" },
    { tool: "git diff", from: old.head, path: "guide.md" },
    { tool: "git show", ref: old.head, path: "guide.md" },
    { tool: "git show", ref: old.head },
  ])
    assert(!JSON.stringify(await git.read(initial(), a)).includes(secret));
  await assert.rejects(
    git.write(initial(), { tool: "git branch", name: secret }),
  );
  await assert.rejects(
    git.write(initial(), { tool: "git commit", message: secret }),
  );
});

test("shared model loop batches Git reads and keeps branch and commit changes in the review draft", async () => {
  const repo = await setup(),
    source = await checkout(repo),
    index = await workspaceIndex();
  index.git = draftGit(source, repo);
  const script = [
    {
      tool: "batch",
      requests: [
        { tool: "git status" },
        { tool: "git log" },
        { tool: "git branches" },
        { tool: "git branch", name: "forbidden" },
      ],
    },
    { tool: "git branch", name: "draft/theme" },
    {
      tool: "write",
      edits: [{ path: "ui/style.css", find: "block", replace: "flex" }],
    },
    { tool: "git diff", path: "ui/style.css" },
    { tool: "git commit", message: "Use flex" },
    { tool: "git switch", name: "main" },
    { tool: "git switch", name: "draft/theme" },
    { tool: "git show", ref: "HEAD", path: "ui/style.css" },
    { tool: "git push" },
    { tool: "finish", message: "Review this branch." },
  ];
  const result = await runAgent({
    tree: source,
    index,
    context: agentContext(
      source,
      "Create a branch and commit a theme change",
      index,
    ),
    ask: async () => JSON.stringify(script.shift()),
    check: async () => ({ ok: true }),
    stage: () => {},
    progress: () => {},
    signal: AbortSignal.timeout(5000),
  });
  assert(result.events[0].result[3].error);
  assert.equal(result.events[8].failed, true);
  assert.match(result.events[3].result, /\+main\{display:flex/);
  assert.match(result.events[7].result, /flex/);
  assert(!result.git.repo.branches.has("forbidden"));
  assert.equal(result.git.repo.branch, "draft/theme");
  assert.equal(repo.branch, "main");
  assert.equal(result.git.repo.history[0].message, "Use flex");
  assert.equal(text(source.get("ui/style.css")), "main{display:block}");
});

test("new app can enter a branch before the first write and commit only its new source", async () => {
  const tree = new Map(),
    git = draftGit(tree, null);
  await git.write(tree, { tool: "git branch", name: "feature/new" });
  const current = initial();
  git.record(tree, current);
  await git.write(current, { tool: "git commit", message: "Create draft" });
  assert.equal(git.repo.branch, "feature/new");
  assert.equal(git.repo.history.length, 1);
  assert.deepEqual(await checkout(git.repo), current);
});

test("node and psidk read loose and packed histories without trusting ambient config", async (t) => {
  const sdk = dirname(dirname(fileURLToPath(import.meta.url)));
  const root = await mkdtemp(join(tmpdir(), "pside-agent-git-"));
  t.after(() => rm(root, { recursive: true, force: true }));
  const source = join(root, "project"),
    repo = await setup(),
    tree = await checkout(repo);
  await createTree(source, tree);
  await saveLocalGit(source, repo);
  const native = (...args) =>
    execFileSync("git", ["-c", "core.hooksPath=/dev/null", ...args], {
      cwd: source,
      encoding: "utf8",
      env: {
        PATH: process.env.PATH,
        HOME: root,
        GIT_CONFIG_NOSYSTEM: "1",
        GIT_CONFIG_GLOBAL: "/dev/null",
      },
    }).trim();
  native("fsck", "--strict", "--full");
  assert.equal(native("status", "--porcelain"), "");
  await writeFile(join(source, "ui/style.css"), "user edit");
  assert.equal(native("status", "--porcelain"), "M ui/style.css");
  const clients = [[process.execPath, [join(sdk, "pside.mjs"), "agent"]]];
  const psidk = process.env.PSIDK_BIN || join(sdk, "../psidk");
  if (
    await access(psidk).then(
      () => true,
      () => false,
    )
  )
    clients.push([psidk, ["agent"]]);
  for (const packed of [false, true]) {
    if (packed) {
      native("repack", "-a", "-d");
      native("pack-refs", "--all");
    }
    await writeFile(
      join(source, ".git/config"),
      "deliberately invalid config\n",
    );
    const copy = await loadLocalGit(source);
    assert.equal(copy.head, repo.head);
    for (const [exe, prefix] of clients) {
      const invoke = (...args) =>
        JSON.parse(
          execFileSync(
            exe,
            [...prefix, "--project", source, "--tool", ...args],
            { encoding: "utf8", env: { PATH: process.env.PATH, HOME: root } },
          ),
        );
      assert.equal(invoke("git-status").changes[0].path, "ui/style.css");
      assert.equal(invoke("git-branches").total, 2);
      assert.equal(invoke("git-log", "--ref", "feature/titles").length, 2);
      assert.match(
        invoke("git-show", "--ref", "main", "--path", "ui/main.tsx").text,
        /initial/,
      );
      assert.match(
        invoke(
          "git-diff",
          "--from",
          "main",
          "--to",
          "feature/titles",
          "--path",
          "ui/main.tsx",
        ).patch,
        /feature/,
      );
    }
    assert.equal(
      await readFile(join(source, ".git/config"), "utf8"),
      "deliberately invalid config\n",
    );
    await rm(join(source, ".git/config"));
  }
});

test("CLI saves the reviewed branch and original refs only in a new direct Git checkout", async (t) => {
  const sdk = dirname(dirname(fileURLToPath(import.meta.url)));
  const root = await mkdtemp(join(tmpdir(), "pside-agent-git-write-"));
  t.after(() => rm(root, { recursive: true, force: true }));
  const source = join(root, "original"),
    copy = join(root, "draft");
  const project = await readTree(join(sdk, "examples/headcount"));
  const repo = await commit(project, null, "Baseline", "Sam", 1700000000);
  await createTree(source, project);
  await saveLocalGit(source, repo);
  const changed =
    text(project.get("src/main.tsx")) + "\n// Original user edit\n";
  await writeFile(join(source, "src/main.tsx"), changed);
  await writeFile(join(source, ".git/config"), "deliberately invalid config\n");
  const script = [
    { tool: "git status" },
    { tool: "git branch", name: "draft/theme" },
    {
      tool: "write",
      edits: [{ path: "src/style.css", find: "#edeae2", replace: "#faf7ee" }],
    },
    { tool: "git commit", message: "Refresh background" },
    { tool: "finish", message: "Checked the draft." },
  ];
  const key = process.env.OPENAI_API_KEY;
  process.env.OPENAI_API_KEY = "unused-test";
  t.after(() => {
    if (key === undefined) delete process.env.OPENAI_API_KEY;
    else process.env.OPENAI_API_KEY = key;
  });
  t.mock.method(globalThis, "fetch", async (url, opts) => {
    assert.equal(url, "https://api.openai.com/v1/responses");
    const prompt = JSON.parse(opts.body).input;
    assert(!prompt.includes("deliberately invalid config"));
    return Response.json({
      status: "completed",
      output: [
        {
          type: "message",
          role: "assistant",
          content: [
            { type: "output_text", text: JSON.stringify(script.shift()) },
          ],
        },
      ],
    });
  });
  let report;
  t.mock.method(console, "error", () => {});
  t.mock.method(console, "log", (s) => {
    report = JSON.parse(s);
  });
  await main([
    "--project",
    source,
    "--output",
    copy,
    "--model",
    "gpt-fixture",
    "Create a draft branch and commit the theme change.",
  ]);
  assert.equal(script.length, 0);
  assert.equal(report.output, copy);
  assert.equal(report.report.ok, true);
  const saved = await loadLocalGit(copy);
  assert.equal(saved.branch, "draft/theme");
  assert.equal(saved.history[0].message, "Refresh background");
  assert.equal(saved.branches.get("main"), repo.head);
  assert.equal(report.git.head, saved.head);
  assert.equal((await loadLocalGit(source)).head, repo.head);
  assert.equal(await readFile(join(copy, "src/main.tsx"), "utf8"), changed);
  assert.equal(await readFile(join(source, "src/main.tsx"), "utf8"), changed);
  assert.match(
    await readFile(join(source, "src/style.css"), "utf8"),
    /#edeae2/,
  );
  assert.match(await readFile(join(copy, "src/style.css"), "utf8"), /#faf7ee/);
  await assert.rejects(access(join(copy, ".git/config")), { code: "ENOENT" });
  const native = (...args) =>
    execFileSync("git", ["-c", "core.hooksPath=/dev/null", ...args], {
      cwd: copy,
      encoding: "utf8",
      env: {
        PATH: process.env.PATH,
        HOME: root,
        GIT_CONFIG_NOSYSTEM: "1",
        GIT_CONFIG_GLOBAL: "/dev/null",
      },
    }).trim();
  native("fsck", "--strict", "--full");
  assert.equal(native("status", "--porcelain"), "M src/main.tsx");
});
