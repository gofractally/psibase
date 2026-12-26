// Node 22+. Only deploy a finished, dedicated release directory. Keep signing
// keys outside it. The CLI reads PSIBASE_TOKEN from its environment.
import { deployedCodeHash } from "./code-hash.mjs";
export { deployedCodeHash };
import { listing, serviceModules } from "./publish.mjs";
import { spawn } from "node:child_process";
import { lstat, readFile, readdir, realpath } from "node:fs/promises";
import { basename, join, resolve, sep } from "node:path";

function check(ok, message) {
  if (!ok) throw new Error(message);
}

function endpoint(value) {
  const url =
    typeof value === "string" && URL.canParse(value) && new URL(value);
  check(
    url &&
      /^https?:$/.test(url.protocol) &&
      !url.username &&
      !url.password &&
      !url.hash &&
      !url.search,
    "Use an HTTP(S) endpoint without credentials, query or fragment.",
  );
  return url.href;
}

function proxyUrl(value) {
  if (typeof value !== "string" || !value.startsWith("unix:"))
    return endpoint(value);
  const socket = value.slice(5);
  check(
    socket.length > 1 &&
      socket.startsWith("/") &&
      socket === resolve(socket) &&
      !/[?#%\\\x00-\x20\x7f]/.test(socket),
    "Use unix:/absolute/path/to/socket.",
  );
  return value;
}

async function inspect(root, account) {
  const files = new Set();
  let bytes = 0;
  async function walk(path, prefix) {
    for (const name of await readdir(path)) {
      check(
        !/[\\\x00-\x1f\x7f\ufffd]/u.test(name),
        "Unsafe file name in release.",
      );
      const file = join(path, name);
      const stat = await lstat(file);
      check(
        stat.isDirectory() || (stat.isFile() && stat.nlink === 1),
        "Release must contain only regular files and directories, without links.",
      );
      check(!name.startsWith("."), "Remove hidden files before deploying.");
      if (stat.isDirectory()) await walk(file, prefix + name + "/");
      else {
        files.add(prefix + name);
        bytes += stat.size;
      }
    }
  }
  check(
    (await lstat(root)).isDirectory(),
    "Choose a release directory, not a link.",
  );
  await walk(root, "");
  check(
    [...files].some((path) => path.startsWith("site/")),
    "The release needs a nonempty site/.",
  );
  async function metadata(name) {
    check(files.has(name), "Missing " + name);
    const text = await readFile(join(root, name), "utf8");
    let obj;
    try {
      obj = JSON.parse(text);
    } catch {}
    check(
      obj && typeof obj === "object" && !Array.isArray(obj),
      "Invalid " + name,
    );
    return obj;
  }
  const app = await metadata("psibase.json");
  await metadata("profile.json");
  check(
    app.account === undefined || app.account === account,
    "The selected account does not match psibase.json.",
  );
  const meta = new Map();
  for (const path of files)
    if (path === "psibase.json" || path === "profile.json" || path === "server" || path.startsWith("server/"))
      meta.set(path, await readFile(join(root, path)));
  const modules = serviceModules(meta, account).map(({ wasm, ...part }) => ({
    ...part, codeHash: deployedCodeHash(wasm),
  }));
  return { files: files.size, bytes, modules, meta };
}

export function installationActions(account, folder, expected, modules) {
  if (!modules.length) return [];
  const actions = [];
  const add = (service, method, data, sender = account) =>
    actions.push({ sender, service, method, data });
  if (modules.length === 2) {
    const name = account + "+1";
    add("accounts", "preapproveAcc", { name });
    add("auth-delg", "newAccount", { name, owner: account, mode: "matchExisting" });
    add("http", "registerServer", { server: name });
  }
  for (const { target, codeHash } of modules)
    add("setcode", "authCode", { service: target, codeHash, vmType: 0, vmVersion: 0 });
  add("ipfs", "deploy", { folder, code: modules.map(({sub, name}) => ({sub, name})), site: false });
  for (const { target, source } of modules)
    add("packages", "setSchema", { schema: JSON.parse(source) }, target);
  add("appstore", "install", { folder, expected, schemas: modules.map(m => m.source) });
  return actions;
}

// Never forward raw output or child-process errors, which may include key
// paths, arguments, or credentials from the local CLI.
function run(program, step, args, input) {
  return new Promise((done, fail) => {
    const error = () => fail(new Error("Could not run " + step + "."));
    try {
      const child = spawn(program, args, {
        stdio: ["pipe", "pipe", "ignore"],
        shell: false,
      });
      let text = "";
      child.stdout.setEncoding("utf8");
      child.stdout.on("data", (data) => {
        text += data;
      });
      child.once("error", error);
      child.once("close", (code) => {
        if (code === 0) return done(text);
        const reason =
          step === "appstore.release"
            ? " The upload remains staged. Check Files permission and the installed App Store version."
            : "";
        fail(new Error(step + " failed (exit " + code + ")." + reason));
      });
      child.stdin.on("error", error);
      child.stdin.end(input);
    } catch {
      error();
    }
  });
}

// The upload plan is calculated from the local snapshot, before any
// transactions. Require both the initial plan and a successful final receipt.
// Never take the expected ID from a fresh network lookup.
function stagedCid(output, root, { files, bytes, account, folder }) {
  const lines = output.trimEnd().split(/\r?\n/);
  const prefix =
    root + ": " + files + " files, " + bytes + " bytes, folder id ";
  const first = lines[0];
  const cid = first.slice(prefix.length);
  check(
    first.startsWith(prefix) &&
      /^bafybei[a-h][a-z2-7]{50}[aeimquy4]$/.test(cid),
    "Files did not report the local folder CID. No release was requested.",
  );
  const dest = account + folder;
  check(
    lines.at(-1) === "Uploaded. " + dest + " is now folder " + cid ||
      lines.at(-1) === dest + " is this folder already: nothing to do",
    "Could not confirm the staged folder. No release was requested.",
  );
  return cid;
}

/** A dry run validates local inputs only. Files permission is checked on chain. */
export async function deploy(
  dir,
  {
    node,
    account,
    dryRun = true,
    list = false,
    sign,
    folder,
    ca,
    proxy,
    psibase = "psibase",
    beforeRelease,
  } = {},
) {
  check(
    typeof dir === "string" && dir.trim() && !/[\n\r\0]/.test(dir),
    "Choose an assembled release directory.",
  );
  check(
    typeof account === "string" &&
      account.length <= 24 &&
      /^[a-z0-9]+(-[a-z0-9]+)*$/.test(account),
    "Choose the app's primary account explicitly.",
  );
  check(typeof dryRun === "boolean", "dryRun must be a boolean.");
  const root = resolve(dir);
  folder ??= basename(root);
  check(
    typeof folder === "string" &&
      /^\/?[a-zA-Z0-9_][a-zA-Z0-9._-]{0,254}$/.test(folder),
    "Choose one top-level release folder of at most 255 characters.",
  );
  folder = "/" + folder.replace(/^\//, "");
  check(
    !/^\/(site|apps)(\/|$)/.test(folder),
    "Choose a separate release folder outside /site and /apps.",
  );
  const args = ["--api", endpoint(node)];
  if (proxy) args.push("--proxy", proxyUrl(proxy));
  if (ca) args.push("--ca", resolve(ca));
  for (const key of [sign].flat()) {
    if (key === undefined) continue;
    check(
      typeof key === "string" &&
        key.trim() &&
        !/^pkcs11:|^[KL5][1-9A-HJ-NP-Za-km-z]{50,51}$/.test(key),
      "Provide a signing key file outside the release.",
    );
    const path = resolve(key);
    const actual = dryRun ? path : await realpath(path).catch(() => null);
    check(
      actual &&
        !actual.startsWith((await realpath(root)) + sep) &&
        !path.startsWith(root + sep),
      "Use an existing signing key file outside the release.",
    );
    args.push("--sign", path);
  }
  const { modules, meta, ...totals } = await inspect(root, account);
  const report = {
    dryRun,
    account,
    folder,
    steps: ["upload", ...(modules.length ? ["appstore.install"] : []), "appstore.release"],
    ...(modules.length && {
      services: modules.map(({ target, codeHash }) => ({ account: target, codeHash })),
    }),
    scope: dryRun
      ? modules.length ? "Local service, schema and site checks only. No upload or signature." : "Local site checks only. No CID, permissions, network or signing checks."
      : "Site staged in Files and released through App Store.",
    ...totals,
  };
  let card;
  if (list) {
    const { title, summary, category } = listing(meta, account);
    card = {
      sender: account,
      service: "appstore",
      method: "list",
      data: { folder: "/site", name: title, line: summary, category },
    };
    report.steps.push("appstore.list");
  }
  if (dryRun) return report;

  const upload = await run(psibase, "psibase files upload", [
    "files",
    "upload",
    ...args,
    "--sender",
    account,
    "--to",
    folder,
    root,
  ]);
  const cid = stagedCid(upload, root, report);
  const again = await inspect(root, account);
  check(again.files === totals.files && again.bytes === totals.bytes &&
    again.meta.size === meta.size && [...meta].every(([path, bytes]) => again.meta.get(path)?.equals(bytes)),
    "The release changed during upload. No installation was requested.");
  await beforeRelease?.();
  const action = {
    sender: account,
    service: "appstore",
    method: "release",
    data: { folder, expected: cid },
  };
  await run(
    psibase,
    "appstore.release",
    ["push", ...args, "-"],
    JSON.stringify([...installationActions(account, folder, cid, modules), action, ...(card ? [card] : [])]),
  );
  return { ...report, cid };
}
