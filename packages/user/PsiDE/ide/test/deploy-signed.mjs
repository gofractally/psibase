/** Integration test. Run with psinode-rs, psibase, and a package mirror.
 * Keys and the Rust node live only in a temporary folder. No TCP listener.
 */
import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { generateKeyPairSync } from "node:crypto";
import { once } from "node:events";
import { mkdtemp, rm, stat, writeFile, cp } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { deploy } from "../deploy.mjs";

const [node, psibase, packages] = process.argv.slice(2).map((p) => resolve(p));
if (!packages) throw Error("Usage: node test/deploy-signed.mjs PSINODE_RS PSIBASE PACKAGES");
const root = await mkdtemp("/tmp/pside-signed-");
const socket = join(root, "socket");
const host = "signed.localhost";
const url = "http://" + host + "/";
const proxy = "unix:" + socket;
const sign = join(root, "key.pem");
const pub = join(root, "key.pub");
const release = join(root, "release");
const account = "headcount";
// deploy() inherits the current environment when it invokes psibase.
const path = process.env.PATH;
for (const key of Object.keys(process.env)) delete process.env[key];
Object.assign(process.env, {
  PATH: path, HOME: root, PSIBASE_PACKAGE_DIR: packages,
  PSIBASE_DATADIR: dirname(packages), PSINODE_RS_PREFIX: resolve(packages, "../../.."),
});
const run = (...args) => execFileSync(psibase, [...args, "--api", url, "--proxy", proxy], {
  cwd: root, timeout: 360000, stdio: ["ignore", "pipe", "pipe"], encoding: "utf8",
});
const proc = spawn(node, [join(root, "chain"), "--producer", "prod", "--host", host,
  "--listen", socket, "--insecure-test-mode"], { cwd: root, stdio: "ignore" });
try {
  for (let i = 0; i < 240; ++i) {
    assert.equal(proc.exitCode, null, "Rust node stopped before boot");
    if (await stat(socket).then((s) => s.isSocket(), () => false)) break;
    await sleep(250);
  }
  assert.ok((await stat(socket)).isSocket());
  run("boot", "--producer", "prod", "--package-source", packages,
      "TestDefault", "Ipfs", "AppStore", "VerifyBr1");
  const keyPair = () => generateKeyPairSync("ec", {
    namedCurve: "prime256v1",
    privateKeyEncoding: { type: "pkcs8", format: "pem" },
    publicKeyEncoding: { type: "spki", format: "pem" },
  });
  const pair = keyPair();
  await writeFile(sign, pair.privateKey, { mode: 0o600 });
  await writeFile(pub, pair.publicKey);
  await cp(new URL("fixture/", import.meta.url), release, { recursive: true });
  // The curve alone would imply verify-r1. Only the account knows verify-br1.
  run("create", "--key", "verify-br1=" + pub, account);
  console.log("Fresh account created with verify-br1.");
  const other = join(root, "unregistered.pem");
  await writeFile(other, keyPair().privateKey, { mode: 0o600 });
  assert.throws(
    () => run("files", "upload", "--sender", account, "--sign-account", account,
              "--sign", other, release),
    (e) => e.status !== 0 && /not in headcount's auth-sig record/.test(e.stderr),
    "The CLI must reject an unregistered key before uploading",
  );
  const report = await deploy(release, {
    node: url, account, dryRun: false, sign, proxy, psibase, folder: "/stage",
  });
  assert.match(report.cid, /^bafybei/);
  console.log("Signed both the upload and the App Store release.", report.cid);
} finally {
  if (proc.exitCode === null && !proc.signalCode) {
    const exit = once(proc, "exit");
    proc.kill();
    const timer = setTimeout(() => proc.kill("SIGKILL"), 15000);
    try { await exit; } finally { clearTimeout(timer); }
  }
  await rm(root, { recursive: true, force: true });
}
