// Node 22+. Mount local repositories explicitly. The manifest cannot choose a
// filesystem location, remote, command or hook. Read immutable Git blobs only.
import { execFileSync } from "node:child_process";
import { mkdir, readFile, realpath, stat, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { parseArgs } from "node:util";
import { maxFiles, maxSourceBytes, resolveWorkspace } from "./workspace-resolver.mjs";

const usage = `node workspace-cli.mjs workspace.json --repo apps=/path/to/repository [--repo ...] [--out NEW_DIRECTORY]
{"format":1,"projects":[{"name":"tickets","repo":"apps","path":"packages/Tickets","commit":"FULL_GIT_ID","runtime":["tokens"]}]}
Use a full commit and/or a PsiDE source hash (hash alone checks HEAD). Build edges name included projects.
Print the lock as JSON. --out also writes workspace.lock and projects/<name>/ into a new directory.`;
const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });

function repository(cwd) {
  const git = (args, input, maxBuffer = 16 << 20) => execFileSync("git", [
    "--no-pager", "--no-replace-objects", "-c", "core.fsmonitor=false",
    "-c", "core.hooksPath=/dev/null", "-c", "protocol.allow=never", ...args,
  ], {
    cwd, input, maxBuffer, stdio: ["pipe", "pipe", "pipe"],
    env: {
      PATH: process.env.PATH, LC_ALL: "C", GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null",
      GIT_ALLOW_PROTOCOL: "", GIT_NO_LAZY_FETCH: "1", GIT_OPTIONAL_LOCKS: "0",
      GIT_TERMINAL_PROMPT: "0", GIT_CEILING_DIRECTORIES: dirname(cwd),
    },
  });
  const revision = pin => git(["rev-parse", "--verify", pin + "^{commit}"]).toString().trim();
  let head;
  return ({ path, commit: pin }) => {
    const commit = pin ? revision(pin) : (head ??= revision("HEAD"));
    if (!/^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(commit) || (pin && pin !== commit))
      throw Error("Expected an exact commit.");
    const tree = git(["ls-tree", "-rzl", "--full-tree", path ? commit + ":" + path : commit]);
    let bytes = 0;
    const objects = [];
    for (const line of utf8.decode(tree).split("\0")) {
      if (!line) continue;
      const item = /^100(?:644|755) blob ([a-f0-9]{40}(?:[a-f0-9]{24})?) +(\d+)\t(.+)$/.exec(line);
      if (!item) throw Error("Expected regular Git files without symlinks or submodules.");
      const [, oid, size, name] = item;
      if ((bytes += Number(size)) > maxSourceBytes || objects.length >= maxFiles)
        throw Error("Git source limit exceeded.");
      objects.push({ oid, size: Number(size), name });
    }
    const data = git(["cat-file", "--batch"], objects.map(o => o.oid + "\n").join(""), bytes + objects.length * 100 + 1);
    const files = new Map();
    let offset = 0;
    for (const { oid, size, name } of objects) {
      const header = Buffer.from(oid + " blob " + size + "\n");
      if (!data.subarray(offset, offset + header.length).equals(header) || files.has(name))
        throw Error("Git object mismatch or duplicate file.");
      offset += header.length;
      files.set(name, data.subarray(offset, offset + size));
      offset += size;
      if (data[offset++] !== 10) throw Error("Incomplete Git blob.");
    }
    if (offset !== data.length) throw Error("Unexpected Git output.");
    return { files, commit };
  };
}

async function main() {
  const { positionals, values } = parseArgs({ allowPositionals: true, options: {
    repo: { type: "string", multiple: true }, out: { type: "string" }, help: { type: "boolean" },
  }});
  if (values.help) return console.log(usage);
  if (positionals.length !== 1 || !values.repo?.length) throw Error(usage);
  const repos = new Map();
  for (const mapping of values.repo) {
    const pair = /^([a-z][a-z0-9_-]{0,62})=(.+)$/.exec(mapping);
    if (!pair || repos.has(pair[1])) throw Error("Expected unique --repo name=/local/path.");
    repos.set(pair[1], repository(await realpath(pair[2])));
  }
  if ((await stat(positionals[0])).size > 1 << 20) throw Error("Workspace manifest too large.");
  const spec = JSON.parse(utf8.decode(await readFile(positionals[0])));
  const { files, lock } = await resolveWorkspace(spec, request => {
    if (!repos.has(request.repo)) throw Error("Missing --repo mapping for " + request.repo);
    return repos.get(request.repo)(request);
  });
  const json = JSON.stringify(lock, null, 2);
  if (values.out !== undefined) {
    await mkdir(values.out, { mode: 0o700 });
    for (const [leaf, data] of [...files, ["workspace.lock", json + "\n"]]) {
      const dest = join(values.out, leaf);
      await mkdir(dirname(dest), { recursive: true, mode: 0o700 });
      await writeFile(dest, data, { mode: 0o600, flag: "wx" });
    }
  }
  console.log(json);
}

main().catch(error => { console.error(error.message); process.exitCode = 1; });
