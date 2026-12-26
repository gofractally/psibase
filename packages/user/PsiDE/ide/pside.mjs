#!/usr/bin/env node
import { compilerJobs } from "./build-jobs.mjs";
import { createRequire } from "node:module";
import { existsSync } from "node:fs";
import { isAbsolute, basename, join, resolve, sep } from "node:path";
import { constants } from "node:fs";
import {
  realpath,
  readFile,
  writeFile,
  lstat,
  opendir,
  open,
} from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { parseArgs } from "node:util";
import { home, readTree, createTree, publish, serve } from "./host.mjs";
import { safePath, byteCount, textFile, fingerprint } from "./files.mjs";
import { createProject, localInput } from "./project.mjs";
import {checkPinned as checkSDK,toolchain} from "./pinned.mjs";
import { profile, record, recordText } from "./provenance.mjs";

async function writeSame(file, bytes) {
  try {
    await writeFile(file, bytes, { flag: "wx" });
  } catch (e) {
    if (e.code !== "EEXIST" || !Buffer.from(bytes).equals(await readFile(file)))
      throw e;
  }
}
async function repository(dir, files) {
  const git = (arg) => {
    const r = spawnSync(
      "git",
      ["--no-replace-objects", "-C", dir, "rev-parse", "--verify", arg],
      { encoding: "utf8", shell: false },
    );
    if (r.status !== 0) throw Error("Commit this project in Git first.");
    return r.stdout.trim();
  };
  const commit = git("HEAD^{commit}"),
    tree = git(commit + "^{tree}");
  const { treeId } = await import("./git.mjs");
  if (tree !== (await treeId(files)))
    throw Error(
      "Build inputs differ from the committed Git tree. Use a clean project root with regular, non-executable files only.",
    );
  return { commit, tree };
}
// A verifier must check every published file. Project loading intentionally
// ignores repository internals, so never use it for a candidate release.
const maxBytes = 64 * 1024 * 1024;
async function checkedRead(path, limit) {
  const handle = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW);
  try {
    const stat = await handle.stat();
    if (!stat.isFile() || stat.size > limit)
      throw Error("Choose a regular file within the verification limit.");
    const bytes = new Uint8Array(stat.size);
    for (let offset = 0; offset < bytes.length; ) {
      const { bytesRead } = await handle.read(
        bytes,
        offset,
        bytes.length - offset,
      );
      if (!bytesRead) throw Error("A file changed during verification.");
      offset += bytesRead;
    }
    if ((await handle.stat()).size !== stat.size)
      throw Error("A file changed during verification.");
    return bytes;
  } finally {
    await handle.close();
  }
}
async function candidate(path) {
  const root = resolve(path);
  const meta = await lstat(root);
  if (meta.isFile()) {
    const { unpack } = await import("./archive.mjs");
    return unpack(await checkedRead(root, maxBytes));
  }
  if (!meta.isDirectory())
    throw Error("Choose an app ZIP or folder without links.");
  const result = new Map();
  let remaining = maxBytes, sdkBudget = 512 * 1024 * 1024,
    count = 0;
  async function visit(folder, prefix) {
    for await (const entry of await opendir(folder)) {
      const key = safePath(prefix + entry.name);
      if (++count > 8192 || key.split("/").length > 13)
        throw Error("Too many files or nested folders.");
      const file = join(folder, entry.name);
      if (entry.isDirectory()) {
        await visit(file, key + "/");
      } else {
        if (!entry.isFile() || result.has(key) || result.size >= 4096)
          throw Error("Expected up to 4,096 distinct regular files.");
        const sdk = key.startsWith("site/sdk/");
        const bytes = await checkedRead(file, sdk ? sdkBudget : remaining);
        if (sdk) sdkBudget -= bytes.length;
        else remaining -= bytes.length;
        result.set(key, bytes);
      }
    }
  }
  await visit(root, "");
  return result;
}
function clean(text) {
  return String(text)
    .replace(/[\u0000-\u001f\u007f-\u009f]/g, " ")
    .slice(0, 2048);
}
async function verifyApp(path, opts) {
  if (opts.report !== undefined && !["json", "text"].includes(opts.report))
    throw Error("Use --report json or --report text.");
  const log = opts.report === "json" ? () => {} : (s) => console.log(clean(s));
  let result;
  try {

    let files, cid;
    if (opts.network !== undefined) {
      const { readStore } = await import("./store-read.mjs");
      ({ files, cid } = await readStore(opts.network, path, log));
    } else {
      if (path.startsWith("@"))
        throw Error("Supply --network https://network.tld for an @account.");
      files = await candidate(path);
    }
    const {verifyBundle}=await toolchain(files);
    result = await verifyBundle(files, log);
    result.bundle = await fingerprint(files);
    if (cid) result.cid = cid;
  } catch (err) {
    const message = clean(err.message || err);
    result = {
      ok: false,
      status: "unavailable",
      summary: message,
      errors: [message],
      files: [],
    };
  }
  result.jobs = compilerJobs();
  if (opts.report === "json") {
    console.log(JSON.stringify(result));
  } else {
    console.log(result.status + " · " + clean(result.summary));
    for (const key of ["source", "release", "bundle", "cid"])
      if (result[key]) console.log(key + "  " + clean(result[key]));
    for (const row of result.files)
      if (row.status !== "match")
        console.error(
          row.status +
            "  " +
            clean(row.path) +
            (row.reason ? " · " + clean(row.reason) : ""),
        );
  }
  if (!result.ok) process.exitCode = 1;
}

const usage = `PsiDE   Psi Development Environment
  pside test [DIR] [--list | --suite NAME [--case NAME] | --all | --ui] [--browser chromium|webkit] [--json]
  pside audit [DIR] [--json] [--migrate-deployed]
  pside audit --standards [--json]
  pside agent [--project DIR] [--output NEW_DIR] [--network ORIGIN] [--model studio] [--tool apps|api|docs|list|read|search|build|test] [PROMPT]
  pside agent --project DIR --tool git-status|git-branches|git-log|git-show [--ref REV] [--path FILE]
  pside agent --project DIR --tool git-diff [--from REV] [--to REV] [--path FILE]
  pside web [--port 4184] [--allow-deploy --node URL --account NAME --sign KEYFILE]
  pside web [--port 4184] --ai-model MODEL
  pside new DIR [--template react|rust|cpp] [--account NAME]
  pside new DIR --example headcount|gate|tickets
  pside lock DIR
  pside verify APP_DIR|APP.zip [--report json]
  pside verify @account --network https://network.tld [--report json]
  pside verify SOURCE_DIR --record FILE
  pside schema embed|extract|verify ...
  pside view DIR [FILE]
  pside edit DIR FILE
  pside build DIR [--out NEW_DIR] [--release] [--clean] [--clear-cache]
  pside deps list|check|add|update|remove|bindings|export|vendor DIR [--account NAME] [--methods NAMES] [--network ORIGIN | --source DIR] [--out NEW_DIR]
  pside deploy RELEASE_DIR --node URL --account NAME [--sign KEYFILE] [--list] [--apply]
Locked builds and agent checks share a compiler cache. Set PSIDE_CACHE_DIR to an absolute path to override its location.
Use --clean to bypass the cache or --clear-cache to empty it before building. Verify always builds clean.
Build output includes the complete source/ snapshot. --release also records a clean, SDK-locked Git version when available. Deploy validates locally unless --apply is present.
Additional deployment options include --psibase PATH, --ca PATH, --proxy URL and --folder /release.
Set OPENAI_API_KEY in the terminal for --ai-model. Up to 12 billable requests per server session. This mode cannot deploy.
Set EDITOR to an editor executable. Use Node 22+.`;
async function main() {
  if (process.argv[2] === "audit" || process.argv[2] === "test") {
    const args = process.argv.slice(3);
    const read = async (dir) => {
      // Do not walk an unrelated directory or follow a project symlink.
      if (!(await lstat(dir).catch(() => null))?.isDirectory() ||
          !(await lstat(join(dir, "pside.json")).catch(() => null))?.isFile())
        throw Error("Choose a project with pside.json in its root.");
      return readTree(dir);
    };
    const result = process.argv[2] === "audit"
      ? await (await import("./audit-cli.mjs")).auditCLI(args, read)
      : await (await import("./test-cli.mjs")).testCLI(args, {
          read, serve, env:process.env,
          progress: (line) => { if (process.stderr.isTTY) console.error(line); },
          encode: (data) => Buffer.from(data).toString("base64"),
          drivers() {
            // Only resolve the driver from the SDK, its packaged runtime or
            // an absolute directory explicitly chosen by the operator.
            const own = join(home,"node_modules/playwright-core");
            const packaged = join(home,"../node_modules/playwright-core");
            const chosen = process.env.PLAYWRIGHT_CORE ||
              (existsSync(own) ? own : home.endsWith("/Contents/Resources/lib/PsiDE/") ? packaged : own);
            if (!isAbsolute(chosen)) throw Error("Expected an absolute driver directory.");
            return createRequire(import.meta.url)(chosen);
          },
        });
    process.exitCode = result.code;
    if (result.stderr) console.error(result.text);
    else console.log(result.text);
    return;
  }
  if (process.argv[2] === "deps") return (await import("./dependencies-cli.mjs")).main(process.argv.slice(3));
  if(process.argv[2]==="agent") return (await import("./ai-cli.mjs")).main(process.argv.slice(3));
  if (process.argv[2] === "schema") {
    const { schemaCli } = await import("./schema.mjs");
    return schemaCli(process.argv.slice(3));
  }
  const opt = Object.fromEntries(
    [
      "port",
      "ai-model",
      "account",
      "node",
      "sign",
      "folder",
      "psibase",
      "ca",
      "proxy",
      "example",
      "template",
      "record",
      "report",
      "network",
      "out",
    ].map((k) => [k, { type: "string" }]),
  );
  for (const k of ["allow-deploy", "help", "apply", "list", "release", "clean", "clear-cache"])
    opt[k] = { type: "boolean" };
  const {
    values: v,
    positionals: [verb, dir, file, ...rest],
  } = parseArgs({ allowPositionals: true, options: opt });
  if (!verb || v.help) return console.log(usage);
  if (verb !== "build" && (v.clean || v["clear-cache"]))
    throw Error("--clean and --clear-cache are build options. Verify always builds clean.");
  if (verb !== "web" && v["ai-model"] !== undefined)
    throw Error("--ai-model is available only with pside web.");
  if (verb === "web") {
    if (dir || v.apply || v.folder)
      throw Error(
        "Use web --help. Browser releases use content-specific folders.",
      );
    return serve({ ...v, allowDeploy: v["allow-deploy"], aiModel: v["ai-model"] });
  }
  if (!dir || rest.length || (file && !["view", "edit"].includes(verb)))
    throw Error(usage);
  if (verb === "verify" && v.record === undefined) {
    if (Object.keys(v).some((k) => !["network", "report"].includes(k)))
      throw Error("Use verify BUNDLE [--network ORIGIN] [--report json].");
    return verifyApp(dir, v);
  }
  if (
    v.network !== undefined ||
    v.report !== undefined ||
    (verb !== "verify" && v.record !== undefined)
  )
    throw Error("Select one verification mode.");
  if (verb === "new") {
    if (v.example) {
      if (
        v.template ||
        v.account ||
        !["headcount", "gate", "tickets"].includes(v.example)
      )
        throw Error("Use a known example without template options.");
      await createTree(dir, await readTree(join(home, "examples", v.example)));
    } else {
      const account = v.account || basename(resolve(dir));
      await createTree(dir, await createProject(account, v.template));
    }
    return console.log("Created " + resolve(dir));
  }
  if (verb === "deploy" && v.sign) {
    const signed = await realpath(v.sign).catch(() => resolve(v.sign));
    if (
      signed.startsWith((await realpath(dir)) + sep) ||
      resolve(v.sign).startsWith(resolve(dir) + sep)
    )
      throw Error("Keep the signing key outside the release directory.");
  }
  const files = verb === "deploy" ? await candidate(dir) : await readTree(dir);
  if (verb === "deploy") {
    const hash = await fingerprint(files);
    if (!files.has("psibase.json"))
      throw Error("Choose the built release folder.");
    console.log("Release " + hash);
    if (v.apply && files.has("source/pside.json")) {
      const { verifyBundle } = await toolchain(files);
      const result = await verifyBundle(files, console.log);
      if (!result.ok || !result.locked)
        throw Error("Only a matching locked source snapshot can be published. " + result.summary);
      console.log("Verified " + result.counts.matched + " files before publication.");
    }
    const r = await publish(files, { ...v, dryRun: !v.apply }, hash);
    console.log(
      (r.dryRun ? "Validated locally · no upload" : "Deployed via App Store") +
        "  @" +
        r.account +
        "  " +
        r.folder +
        "  " +
        r.files +
        " files  " +
        r.bytes +
        " bytes" +
        (r.cid ? "  " + r.cid : ""),
    );
    return;
  }
  if (!files.has("pside.json"))
    throw Error("Open a project with pside.json in its root.");
  if (verb === "lock") {
    await writeSame(
      join(dir, "pside.lock"),
      await localInput("sdk/" + profile(files) + ".lock"),
    );
    return console.log(
      "Pinned the bundled SDK. Commit pside.lock with the project.",
    );
  }
  if (verb === "view" && !file)
    return console.log([...files.keys()].join("\n"));
  if (verb === "view" || verb === "edit") {
    if (!file || !files.has(safePath(file)) || !textFile(file))
      throw Error("Choose a text file from the project.");
    if (verb === "view") return process.stdout.write(files.get(file));
    const r = spawnSync(process.env.EDITOR || "vi", [resolve(dir, file)], {
      stdio: "inherit",
      shell: false,
    });
    if (r.status !== 0)
      throw Error("Editor failed. Set EDITOR to a single executable.");
    return;
  }
  if (verb !== "build" && verb !== "verify") throw Error(usage);
  const checkingRecord = verb === "verify";
  const sdk =
    files.has("pside.lock") || checkingRecord ? await checkSDK(files) : null;
  const { buildWithArtifacts, withSource } = await toolchain(files);
  const built = await buildWithArtifacts(files, console.log, undefined, {
    sdk,
    clean: checkingRecord || !!v.clean,
    clearCache: !!v["clear-cache"],
  });
  const {limit, peak, fallbacks} = compilerJobs();
  console.log(`Compiler jobs  limit ${limit} · peak ${peak} · fallbacks ${fallbacks}`);
  const account = built.account,
    out = withSource(files, built.files);
  const hash = await fingerprint(out);
  let source = null,
    receipt = null;
  if (checkingRecord) source = await repository(dir, files);
  else if (v.release && sdk) {
    // Git enriches the detached receipt only. The snapshot remains sufficient
    // to rebuild an exported folder, even for an uncommitted workspace.
    try {
      source = await repository(dir, files);
    } catch (e) {
      console.log("No Git record · " + clean(e.message));
    }
  }
  if (source)
    receipt = await record(
      files,
      { account, files: out },
      source.commit,
      source.tree,
      sdk,
    );
  if (checkingRecord) {
    const { isDeepStrictEqual } = await import("node:util");
    const previous = JSON.parse(await readFile(v.record, "utf8"));
    let matched = hash;
    if (!isDeepStrictEqual(previous, receipt)) {
      // Earlier detached records fingerprinted only the compiled files.
      matched = await fingerprint(built.files);
      if (!isDeepStrictEqual(previous, { ...receipt, release: matched }))
        throw Error(
          "Source, account, SDK or rebuilt output differs from the build record.",
        );
    }
    return console.log(
      "Matched commit " + source.commit + " and release " + matched,
    );
  }
  const dest = resolve(
    v.out || join(resolve(dir), "..", account + "-" + hash.slice(0, 16)),
  );
  if (dest === resolve(dir) || dest.startsWith(resolve(dir) + sep))
    throw Error("Choose an output outside the source folder.");
  try {
    await createTree(dest, out);
  } catch (e) {
    if (
      e.code !== "EEXIST" ||
      (await fingerprint(await candidate(dest))) !== hash
    )
      throw e;
  }
  if (receipt) {
    const path = dest + ".pside.json";
    await writeSame(path, recordText(receipt));
    console.log("Git " + source.commit + "\nBuild record " + path);
  }
  console.log(
    "Built " + dest + "  " + byteCount(out) + " bytes\nRelease " + hash,
  );
}
main().catch((e) => {
  console.error("PsiDE · " + e.message);
  process.exitCode = 1;
});
