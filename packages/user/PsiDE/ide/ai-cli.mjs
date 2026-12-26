// Same project, catalog, constrained operations and checks as the editor. No shell.
import { parseArgs } from "node:util";
import { dirname, resolve, sep } from "node:path";
import { realpath } from "node:fs/promises";
import { gitReads } from "./ai-git.mjs";
import { loadLocalGit, saveLocalGit } from "./ai-git-cli.mjs";
import { readTree, createTree } from "./host.mjs";
import { checkPinned, toolchain } from "./pinned.mjs";
import { askStudio } from "./ai-local.mjs";
import {
  workspaceIndex,
  compileScope,
  projectTool,
  agentContext,
  runAgent,
  agentDebugger,
  draftGit,
  applyPatch,
  manageDependencies,
} from "./ai-workspace.mjs";
import { chainTools } from "./ai-tools.mjs";
import { nodeChain, spawnDebugWorker } from "./ai-chain-node.mjs";
import { createDebugger } from "./debug.mjs";
import { testFunding } from "./test-funding.mjs";
import { Readable } from "node:stream";
import { EventEmitter } from "node:events";
import { createAiRelay } from "./ai-relay.mjs";

const toolNames = [
  ...gitReads,
  "chain",
  "debug",
  "list",
  "ls",
  "find",
  "tree",
  "search",
  "grep",
  "rg",
  "read",
  "cat",
  "head",
  "tail",
  "sed",
  "api",
  "apps",
  "example",
  "docs",
  "skill",
  "exec_command",
  "apply_patch",
  "read_file",
  "dependencies",
  "typecheck",
  "intellisense",
  "verify",
  "tools",
  "build",
  "test",
];

function parse(argv) {
  const names = [
    "tool",
    "project",
    "output",
    "network",
    "model",
    "path",
    "account",
    "query",
    "pattern",
    "action",
    "language",
    "offset",
    "line",
    "lines",
    "ref",
    "from",
    "to",
  ];
  const { values: v, positionals } = parseArgs({
    args: argv,
    allowPositionals: true,
    options: Object.fromEntries(names.map((k) => [k, { type: "string" }])),
  });
  const tool = (v.tool = v.tool?.replace(/^git-/, "git "));
  if (v.ref !== undefined && !["git log", "git show"].includes(tool))
    throw Error("Use --ref with git-log or git-show.");
  if ((v.from !== undefined || v.to !== undefined) && tool !== "git diff")
    throw Error("Use --from and --to with git-diff.");
  if (tool !== undefined && !toolNames.includes(tool))
    throw Error("Choose --tool " + toolNames.join(", ") + ".");
  if (v.pattern !== undefined) {
    if (v.query !== undefined) throw Error("Choose --query or --pattern.");
    v.query = v.pattern;
  }
  for (const [key, min, max] of [
    ["line", 1, 4294967295],
    ["lines", 1, 240],
    ["offset", 0, Number.MAX_SAFE_INTEGER],
  ]) {
    if (v[key] === undefined) continue;
    const n = Number(v[key]);
    if (!/^\d+$/.test(v[key]) || !Number.isSafeInteger(n) || n < min || n > max)
      throw Error(
        "Use an integer between " + min + " and " + max + " for --" + key + ".",
      );
    v[key] = n;
  }
  if (tool) {
    if (v.output !== undefined && tool !== "apply_patch")
      throw Error("Use --output with a project generation prompt.");
    if (tool === "apply_patch" && (!v.output || !v.query))
      throw Error("Use --query with a patch and --output NEW_DIR.");
    if (
      !v.project &&
      !["apps", "api", "docs", "skill", "example", "tools"].includes(tool)
    )
      throw Error("Supply --project DIR for --tool " + tool + ".");
    if (
      !v.path &&
      ["read", "read_file", "head", "tail", "sed", "cat"].includes(tool)
    )
      throw Error("Supply --path RELATIVE for --tool " + tool + ".");
    if (["api", "docs", "example"].includes(tool)) {
      if (!v.account?.trim())
        throw Error("Supply --account NAME for --tool " + tool + ".");
      v.account = v.account.trim().replace(/^@/, "").toLowerCase();
      if (v.account === "profile") v.account = "profiles";
    }
    if (
      v.line !== undefined &&
      !["cat", "head", "sed", "read_file"].includes(tool)
    )
      throw Error("Use --line with cat, head or sed.");
    if (
      v.lines !== undefined &&
      !["cat", "head", "tail", "sed", "read_file"].includes(tool)
    )
      throw Error("Use --lines with cat, head, tail or sed.");
    if (
      ["ls", "find", "tree", "list"].includes(tool) &&
      ["./", "."].includes(v.path)
    )
      v.path = "";
  }
  return { v, positionals };
}

export async function main(argv) {
  const { v, positionals } = parse(argv);
  const project = v.project ? await readTree(resolve(v.project)) : new Map();
  if (v.output && v.project) {
    const source = await realpath(resolve(v.project));
    const parent = await realpath(dirname(resolve(v.output)));
    if (parent === source || parent.startsWith(source + sep))
      throw Error("Choose an output outside the source project.");
  }
  if (v.project && !project.has("pside.json"))
    throw Error("Point --project at a PsiDE source project.");
  const signal = AbortSignal.timeout(60 * 60_000),
    log = (s) =>
      console.error(
        String(s)
          .replace(/[\x00-\x1f\x7f]/g, " ")
          .slice(0, 740),
      );
  async function check(tree, options = {}) {
    try {
      if (options.typecheck || options.verifyDraft || options.intellisense !== undefined) {
        const { inspectDraft } = await import("./ai-check.mjs");
        return await inspectDraft(tree, options, log);
      }
      const sdk = await checkPinned(tree);
      const tools = await toolchain(tree);
      const built = await tools.buildWithArtifacts(tree, log, undefined, {
        sdk,
      });
      const service =
        tree.has("pside.json") &&
        JSON.parse(new TextDecoder().decode(tree.get("pside.json"))).cargo ===
          "funding-v1" &&
        built.files.has("server/give.wasm")
          ? await testFunding(built.files, log)
          : null;
      const report = {
        ok: true,
        message:
          "Built " +
          built.files.size +
          " files" +
          (service
            ? " · " +
              service.checks +
              " service checks, " +
              service.refused +
              " refusals"
            : "") +
          ". Run the UI scenario in PsiDE. " +
          compileScope(tree, built.files),
        efficiency: service?.efficiency,
        checks: service?.checks,
        refused: service?.refused,
        balances: service?.balances,
      };
      // Only the in-process tool loop can inspect build files. Keep the CLI
      // report compact even when a Wasm service was generated.
      Object.defineProperty(report, "artifacts", { value: built.files });
      return report;
    } catch (e) {
      return { ok: false, message: e.message.slice(-1400) };
    }
  }
  const output = (x) => console.log(JSON.stringify(x, null, 2));
  if (v.tool === "tools") return output(chainTools);
  if (v.tool === "chain" || v.tool === "debug") {
    const script = v.path && project.get(v.path);
    if (!script)
      throw Error(
        "Supply --path to a project JSON array of " + v.tool + " actions.",
      );
    const steps = JSON.parse(new TextDecoder().decode(script));
    if (!Array.isArray(steps) || !steps.length || steps.length > 128)
      throw Error("Provide between 1 and 128 " + v.tool + " steps.");
    const matches = (actual, expected) => {
      if (actual === expected) return true;
      if (
        !actual ||
        typeof actual !== "object" ||
        !expected ||
        typeof expected !== "object"
      )
        return false;
      return Object.entries(expected).every(
        ([key, value]) =>
          Object.hasOwn(actual, key) && matches(actual[key], value),
      );
    };
    const lab =
      v.tool === "debug"
        ? agentDebugger(createDebugger(log, spawnDebugWorker))
        : nodeChain(log);
    try {
      let last;
      const results = [];
      for (const step of steps) {
        if (v.tool === "chain" && step.id === "$pending") {
          const { app, row, id } = last?.pending ?? {};
          const expect = step.expect;
          const identified =
            app === "nft"
              ? expect?.account && expect.operation
              : expect?.what && expect.user;
          if (!identified || step.app !== app || !matches(row, expect))
            throw Error(
              "Pending approval does not match the expected app and request.",
            );
          step.id = id;
        }
        last = await lab.run(project, step, signal);
        if (step.assert && !matches(last, step.assert))
          throw Error(v.tool + " assertion failed after " + step.action);
        if (last.reply?.error && !step.assert?.reply?.error)
          throw Error(last.reply.error);
        results.push(last);
      }
      output(results);
    } finally {
      lab.dispose();
    }
    return;
  }
  if (v.tool === "dependencies") {
    const result = await manageDependencies(project, v, true, v.network);
    if (result.report?.ok === false) process.exitCode = 1;
    return output(result);
  }
  if (v.tool === "apply_patch") {
    const draft = applyPatch(project, v.query);
    if (!draft.has("pside.json")) throw Error("Keep the project manifest.");
    await createTree(resolve(v.output), draft);
    return output({ message: "Patched a new draft.", output: v.output });
  }
  if (["test", "build", "typecheck", "verify", "intellisense"].includes(v.tool)) {
    let intellisense;
    if (v.tool === "intellisense") {
      try {
        intellisense = JSON.parse(v.query);
      } catch {
        throw Error('Use --query with JSON such as {"kind":"diagnostics","path":"ui/main.tsx"}.');
      }
    }
    const report = await check(project, {
      intellisense,
      typecheck: v.tool === "typecheck",
      verifyDraft: v.tool === "verify",
    });
    output(report);
    if (!report.ok) process.exitCode = 1;
    return;
  }
  const gitTool = gitReads.includes(v.tool);
  const git =
    !v.tool || gitTool || v.tool === "exec_command"
      ? draftGit(
          project,
          v.project ? await loadLocalGit(resolve(v.project)) : null,
        )
      : undefined;
  if (gitTool) return output(await git.read(project, v));
  if (v.tool === "exec_command")
    return output(
      await projectTool(
        project,
        { tool: v.tool, cmd: v.query, workdir: v.path },
        { git },
      ),
    );
  const index = await workspaceIndex(v.network, signal);
  index.git = git;
  if (v.tool === "example") return output(await index.example(v));
  if (v.tool === "skill") return console.log(index.guide);
  if (v.tool) return output(await projectTool(project, v, index));
  if (!positionals.length)
    throw Error(
      "Use agent --tool apps or agent --output NEW_DIR 'Build an app…'.",
    );
  index.maxCalls = !v.model || v.model === "studio" ? 36 : 12;
  const lab = nodeChain(log);
  index.debug = createDebugger(log, spawnDebugWorker);
  index.chain = (tree, input, signal) => lab.run(tree, input, signal);
  const context = agentContext(project, positionals.join(" "), index);
  const model = v.model ?? "studio";
  let ask = askStudio;
  if (model !== "studio") {
    if (!/^gpt-[.a-zA-Z0-9_-]+$/.test(model))
      throw Error("Choose studio or a GPT model ID.");
    const relay = createAiRelay(model);
    ask = async (prompt, signal) => {
      const req = Readable.from([Buffer.from(JSON.stringify({ prompt }))]);
      req.headers = {};
      req.setTimeout = () => {};
      const res = new EventEmitter();
      let reply;
      await relay.propose(
        req,
        res,
        (code, x) => {
          reply = x;
        },
        signal,
      );
      if (!reply?.reply)
        throw Error(reply?.error || "The model did not return a response.");
      return reply.reply;
    };
  }
  const r = await runAgent({
    tree: project,
    context,
    index,
    ask,
    check,
    signal,
    progress: log,
    stage: () => {},
  }).finally(() => {
    lab.dispose();
    index.debug.dispose();
  });
  if (r.tree !== project) {
    if (!v.output)
      throw Error("Specify a new --output folder to save the project.");
    await createTree(resolve(v.output), r.tree);
    if (git.changed && git.repo)
      await saveLocalGit(resolve(v.output), git.repo);
  }
  output({
    message: r.message,
    project: r.title,
    output: r.tree !== project ? v.output : undefined,
    report: r.report,
    network: index.status,
    git: git.changed ? git.session() : undefined,
  });
}
