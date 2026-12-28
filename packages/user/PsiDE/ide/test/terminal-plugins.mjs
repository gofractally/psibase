// Load actual Wasm through clpsi's normal account fetch path. The only
// server is a disposable local socket. No real profile, tools or keys.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";

const [cli, release] = process.argv.slice(2);
if (!cli || !release) throw Error("Usage: node test/terminal-plugins.mjs CLPSI WASM_RELEASE_DIRECTORY");
const apps = ["pside", "git", "github", "ai"];
const modules = new Map();
for (const app of apps) {
  for (const [path, suffix] of [["/client/client-plugin.wasm", "client_plugin"], ["/cli/cli.wasm", "cli_view"]])
    modules.set(app + path, await readFile(join(release, app + "_" + suffix + ".wasm")));
}
const home = await mkdtemp("/tmp/pside-terminal-");
const socket = join(home, "network.sock");
const api = "http://mock.localhost";
const downloads = new Set();
const server = createServer((req, res) => {
  const name = req.headers.host.split(".")[0];
  const key = name + req.url;
  const data = modules.get((["studio", "workshop"].includes(name) ? "pside" : name) + req.url);
  if (req.method !== "GET" || !data) {
    res.writeHead(404).end();
    return;
  }
  downloads.add(key);
  res.writeHead(200, { "content-type": "application/wasm" });
  res.end(data);
});
try {
  await new Promise((resolve, reject) => server.once("error", reject).listen(socket, resolve));
  await writeFile(join(home, "session.json"), JSON.stringify({
    api, proxy: "unix:" + socket, chain: "b".repeat(64), user: "alice", token: "mock",
  }));
  const call = async (...args) => (await promisify(execFile)(resolve(cli),
    ["--local", "--proxy", "unix:" + socket, "-a", api, ...args], {
      cwd: home, timeout: 30_000,
      env: { HOME: home, CLPSI_HOME: home, PATH: "/no-executables" },
    })).stdout;
  for (const account of [...apps, "studio", "workshop"]) {
    assert.match(await call(account, "help"), /clpsi /);
    const screen = await call("open", account, "--headless", "--keys", "wait");
    assert.match(screen, /PsiDE|Git|AI/);
    for (const path of ["/client/client-plugin.wasm", "/cli/cli.wasm"])
      assert(downloads.has(account + path), "missing fetch " + account + path);
  }
  const templates = await call("pside", "templates");
  assert.match(templates, /Freestanding Rust/);
  assert.match(templates, /Freestanding C\+\+/);
  for (const alias of ["studio", "workshop"])
    assert.equal(await call(alias, "templates"), templates);
  await call("pside", "new", "hall", "--template", "rust", "-o", "hall.zip");
  assert.equal((await readFile(join(home, "hall.zip"))).subarray(0,2).toString(), "PK");
  const project = fileURLToPath(new URL("../examples/tickets", import.meta.url));
  assert.match(await call("pside", "audit", project), /@tickets/);
  await call("pside", "deps", project);
  await call("pside", "lock", project, "-o", "pin");
  assert.deepEqual(await readFile(join(home, "pin")), await readFile(join(project, "pside.lock")));
  await assert.rejects(call("pside", "build", project), /preflight only.*[a-f0-9]{64}.*No compilation/);
  await assert.rejects(call("pside", "verify", project), /psidk verify/);
  for (const dir of ["original", "rebuilt"]) {
    await mkdir(join(home, dir, "site"), { recursive: true });
    await writeFile(join(home, dir, "psibase.json"), '{"account":"hall"}');
    await writeFile(join(home, dir, "site/index.html"), "A");
  }
  const compare = () => call("pside", "compare", "original", "rebuilt");
  assert.match(await compare(), /Matched 2 selected files/);
  await writeFile(join(home, "rebuilt/site/index.html"), "B");
  await assert.rejects(compare(), /Different bytes: site\/index.html/);
  await rm(join(home, "rebuilt/site/index.html"));
  await assert.rejects(compare(), /only one release/);
  console.log("Account-loaded plugins and terminal views, aliases, project checks and release comparison passed");
} finally {
  server.close();
  await rm(home, { recursive: true, force: true });
}
