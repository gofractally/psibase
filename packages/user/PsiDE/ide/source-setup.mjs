#!/usr/bin/env node
// Bootstrap from the reviewed manifest using only Node built-ins. This command
// never imports an SDK module or runs a compiler from the donor.
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream } from "node:fs";
import {
  link,
  lstat,
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  realpath,
  rm,
} from "node:fs/promises";
import { join } from "node:path";
import { Readable, Transform } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const root = fileURLToPath(new URL("./", import.meta.url));
const manifest = join(root, "source-setup.json");
const releases = ["cli/cli.wasm", "client/client-plugin.wasm"];
const fixture = "test/native-ticket-reference/release/";
const native = "bin/clpsi";
const vault = "bin/vault.wasm";
const profiles = ["web", "rust", "cpp", "cargo"];
const help = `From a Git checkout of PsiDE with Node 22.13+:
  node source-setup.mjs --from PREPARED_PSIDE_DIRECTORY [--sdk rust|cpp|both] [--with-clpsi]
  node source-setup.mjs --site https://pside.NETWORK --tickets-site https://tickets.NETWORK [--sdk rust|cpp|both]
  node source-setup.mjs --check [--sdk rust|cpp|both]
  node source-setup.mjs --print-manifest   # maintainers only, stdout

The default is both SDKs. Rust includes Cargo. C++ Tickets requires both.
Use --tickets-from RELEASE_DIRECTORY for the two native Tickets test fixtures
or --runtime-only to omit those fixtures. Use --with-clpsi only with --from
or --check for the optional local macOS arm64 executable. See SOURCE.md.`;
const { values: args } = parseArgs({
  options: {
    from: { type: "string" },
    site: { type: "string" },
    sdk: { type: "string" },
    "tickets-site": { type: "string" },
    "tickets-from": { type: "string" },
    "runtime-only": { type: "boolean" },
    "with-clpsi": { type: "boolean" },
    check: { type: "boolean" },
    help: { type: "boolean" },
    "print-manifest": { type: "boolean" },
  },
});
function assert(value, message) {
  if (!value) throw Error(message);
}
// Keep the shared Web tools and lock descriptors for every installation.
// The Cargo driver imports two small shared WASI modules even
// when the selected service implementation uses Rust.
function required(path, sdk) {
  if (sdk === "cpp")
    return path === "sdk/cargo/psidk.json" || (!path.startsWith("sdk/rust/") && !path.startsWith("sdk/cargo/"));
  if (sdk === "rust" && path.startsWith("sdk/cpp/"))
    return path === "sdk/cpp/fs.mjs" || path === "sdk/cpp/wasi.mjs";
  return true;
}
function isFileName(path) {
  return (
    typeof path === "string" &&
    path.length <= 512 &&
    path
      .split("/")
      .every(
        (name) =>
          /^[a-zA-Z0-9_-][a-zA-Z0-9_.-]*$/.test(name) && !name.endsWith("."),
      )
  );
}
function validPath(path) {
  return (
    isFileName(path) &&
    (path.startsWith("sdk/") ||
      releases.includes(path) ||
      releases.some((file) => path === fixture + file) ||
      path === native || path === vault)
  );
}
async function stat(file) {
  return lstat(file).catch((e) => {
    if (e.code === "ENOENT") return;
    throw e;
  });
}
// Check every component, including existing ancestors of missing files.
async function local(base, path, create = false) {
  let dir = base;
  const names = path.split("/");
  const leaf = names.pop();
  for (const name of names) {
    dir = join(dir, name);
    if (create)
      await mkdir(dir).catch((e) => {
        if (e.code !== "EEXIST") throw e;
      });
    const info = await stat(dir);
    if (!info) return;
    assert(
      info.isDirectory(),
      "Refusing link or special directory for " + path,
    );
  }
  const file = join(dir, leaf);
  const info = await stat(file);
  if (info) assert(info.isFile(), "Refusing link or special file for " + path);
  return info || create ? file : undefined;
}
async function inventory(dir, paths = []) {
  const info = await stat(join(root, dir));
  if (!info) return paths;
  assert(info.isDirectory(), "Expected a regular directory at " + dir);
  for (const item of await readdir(join(root, dir), { withFileTypes: true })) {
    const path = dir + "/" + item.name;
    if (item.isDirectory()) await inventory(path, paths);
    else {
      assert(
        item.isFile() && validPath(path),
        "Unexpected path or link in prepared files: " + path,
      );
      paths.push(path);
    }
  }
  return paths;
}
async function digest(file) {
  const hash = createHash("sha256");
  let bytes = 0;
  for await (const chunk of createReadStream(file)) {
    hash.update(chunk);
    bytes += chunk.length;
  }
  return { bytes, sha256: hash.digest("hex") };
}
function same(path, expected, actual) {
  assert(
    expected.bytes === actual.bytes && expected.sha256 === actual.sha256,
    "Size or SHA-256 mismatch for " +
      path +
      ". Use a clean checkout and a matching kit.",
  );
}
function validate(data) {
  assert(
    data.format === 1 &&
      data.algorithm === "sha256" &&
      data.files &&
      typeof data.files === "object",
    "Invalid source-setup.json.",
  );
  const files = new Map(Object.entries(data.files));
  const seen = new Set();
  for (const [path, entry] of files) {
    assert(
      validPath(path) &&
        !seen.has(path.toLowerCase()) &&
        Number.isSafeInteger(entry?.bytes) &&
        entry.bytes >= 0 &&
        /^[a-f0-9]{64}$/.test(entry.sha256),
      "Invalid source-setup.json entry for " + path,
    );
    seen.add(path.toLowerCase());
  }
  for (const path of [
    ...releases,
    ...releases.map((p) => fixture + p),
    ...profiles.flatMap((p) => [
      "sdk/" + p + ".lock",
      "sdk/" + p + "-inputs.json",
    ]),
  ])
    assert(files.has(path), "Missing manifest entry for " + path);
  return files;
}
// Recompute the same canonical sorted path/digest list as files.mjs. Include
// Git-tracked build drivers, which a precompiled SDK alone cannot authenticate.
async function checkProfiles(files, staged) {
  const read = async (path) =>
    JSON.parse(await readFile(staged.get(path) ?? join(root, path), "utf8"));
  const all = files.has("sdk/self.lock") || files.has("sdk/self-inputs.json")
    ? [...profiles, "self"] : profiles;
  for (const profile of all) {
    assert(files.has("sdk/" + profile + ".lock") && files.has("sdk/" + profile + "-inputs.json"),
      "Missing SDK profile " + profile);
    const lock = await read("sdk/" + profile + ".lock");
    const names = await read("sdk/" + profile + "-inputs.json");
    assert(
      lock.format === 1 &&
        lock.algorithm === "sha256-file-list-v1" &&
        lock.profile === "pside-" + profile &&
        Array.isArray(names) &&
        new Set(names).size === names.length,
      "Invalid SDK profile " + profile,
    );
    const rows = [];
    for (const path of names.sort()) {
      assert(isFileName(path), "Invalid SDK input name.");
      if (path.startsWith("sdk/")) {
        assert(files.has(path), "Missing locked input " + path);
        rows.push([path, files.get(path).sha256]);
      } else {
        const file = await local(root, path);
        assert(file, "Missing tracked SDK input " + path);
        rows.push([path, (await digest(file)).sha256]);
      }
    }
    assert(
      createHash("sha256").update(JSON.stringify(rows)).digest("hex") ===
        lock.sdk,
      "Tracked build sources and " +
        profile +
        " SDK lock differ. Check the source revision.",
    );
  }
}
async function printManifest() {
  const paths = await inventory("sdk");
  paths.push(...releases, ...releases.map((p) => fixture + p), native, vault);
  const data = { format: 1, algorithm: "sha256", files: {} };
  for (const path of paths.sort()) {
    const file = await local(root, path);
    assert(file, "Missing maintainer input " + path);
    data.files[path] = await digest(file);
  }
  await checkProfiles(validate(data), new Map());
  process.stdout.write(JSON.stringify(data, null, 2) + "\n");
}
function siteReader(input) {
  const url = new URL(input);
  const loopback = ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname);
  assert(
    (url.protocol === "https:" || (url.protocol === "http:" && loopback)) &&
      url.pathname === "/" &&
      !url.username &&
      !url.password &&
      !url.search &&
      !url.hash,
    "Use a bare HTTPS app origin without credentials.",
  );
  return async (path) => {
    const response = await fetch(new URL(path, url), {
      redirect: "error",
      credentials: "omit",
      cache: "no-store",
      signal: AbortSignal.timeout(300000),
    });
    if (response.status !== 200 || !response.body) {
      await response.body?.cancel();
      throw Error(
        "HTTP " + response.status + " for " + path + " at " + url.origin,
      );
    }
    return Readable.fromWeb(response.body);
  };
}
async function folderReader(input) {
  const base = await realpath(input);
  // A hosted Files release has site/sdk, with CLI and client at its root.
  const packed =
    !(await stat(join(base, "sdk"))) && !!(await stat(join(base, "site")));
  return async (path) => {
    const file = await local(
      base,
      packed && path.startsWith("sdk/") ? "site/" + path : path,
    );
    assert(
      file,
      "Missing " +
        path +
        " in donor. See SOURCE.md for release and fixture paths.",
    );
    return createReadStream(file);
  };
}
async function stage(path, expected, reader, target) {
  const hash = createHash("sha256");
  let bytes = 0;
  const meter = new Transform({
    transform(chunk, _, done) {
      bytes += chunk.length;
      if (bytes > expected.bytes)
        return done(Error("Oversized input for " + path));
      hash.update(chunk);
      done(null, chunk);
    },
  });
  const stream = await reader(path);
  await pipeline(
    stream,
    meter,
    createWriteStream(target, {
      flags: "wx",
      mode: path === native ? 0o755 : 0o644,
    }),
  );
  same(path, expected, { bytes, sha256: hash.digest("hex") });
}
async function setup() {
  if (args.help) {
    console.log(help);
    return;
  }
  if (args["print-manifest"]) {
    assert(Object.keys(args).length === 1, help);
    return printManifest();
  }
  const sdk = args.sdk ?? "both";
  assert(["rust", "cpp", "both"].includes(sdk), "Use --sdk rust, cpp or both.");
  const runtime = args["runtime-only"],
    cli = args["with-clpsi"];
  const tests = args["tickets-site"] || args["tickets-from"];
  assert(
    [args.check, args.from, args.site].filter(Boolean).length === 1 &&
      !(tests && (runtime || args.check)) &&
      !(args["tickets-site"] && args["tickets-from"]) &&
      !(cli && args.site),
    help,
  );
  const files = validate(JSON.parse(await readFile(manifest, "utf8")));
  if (runtime) for (const path of releases) files.delete(fixture + path);
  if (!cli) {
    files.delete(native);
    files.delete(vault);
  } else assert(files.has(native) && files.has(vault), "The CLI needs its matching Vault module.");
  for (const dir of ["sdk", "client", "cli"]) {
    for (const path of await inventory(dir))
      assert(files.has(path), "Unexpected prepared file " + path);
  }
  const missing = [];
  let bytes = 0;
  let count = 0;
  for (const [path, expected] of files) {
    const file = await local(root, path);
    // Never request the other compiler. If previously installed, still
    // authenticate it before extending the kit with the selected SDK.
    if (!file && !required(path, sdk)) continue;
    bytes += expected.bytes;
    count++;
    if (!file) missing.push(path);
    else same(path, expected, await digest(file));
  }
  if (args.check && missing.length)
    throw Error(
      "Missing " +
        missing.length +
        " files including " +
        missing[0] +
        ". See SOURCE.md.",
    );
  const staged = new Map();
  const temp = missing.length
    ? await mkdtemp(join(root, ".source-setup-"))
    : null;
  try {
    if (missing.length) {
      const primary = args.from
        ? await folderReader(args.from)
        : siteReader(args.site);
      const ticketReader = args["tickets-from"]
        ? await folderReader(args["tickets-from"])
        : args["tickets-site"]
          ? siteReader(args["tickets-site"])
          : null;
      if (
        args.site &&
        !ticketReader &&
        missing.some((p) => p.startsWith(fixture))
      )
        throw Error(
          "The hosted site omits test fixtures. Supply --tickets-from, --tickets-site or --runtime-only.",
        );
      for (const path of missing) {
        const target = join(temp, String(staged.size));
        const reader =
          path.startsWith(fixture) && ticketReader
            ? (p) => ticketReader(p.slice(fixture.length))
            : primary;
        try {
          await stage(path, files.get(path), reader, target);
        } catch (e) {
          throw Error("Cannot prepare " + path + ". " + e.message);
        }
        staged.set(path, target);
        if (staged.size % 50 === 0)
          console.log(
            "Checked " +
              staged.size +
              " of " +
              missing.length +
              " missing files.",
          );
      }
    }
    await checkProfiles(files, staged);
    // Publish only after the entire set has passed. Hard links install each
    // complete file without overwriting an existing file or creating a copy.
    for (const [path, file] of staged)
      await link(file, await local(root, path, true));
  } finally {
    if (temp) await rm(temp, { recursive: true, force: true });
  }
  console.log(
    "Verified " +
      count +
      " files (" +
      bytes +
      " bytes) and all included SDK locks. Installed " +
      staged.size +
      " files.",
  );
  if (sdk !== "both")
    console.log(
      "Checked Web and " + (sdk === "rust" ? "Rust with Cargo." : "C++."),
    );
  if (runtime)
    console.log(
      "Runtime only. The two native Tickets test fixtures were excluded.",
    );
}
try {
  await setup();
} catch (e) {
  console.error(e.message);
  process.exitCode = 1;
}
