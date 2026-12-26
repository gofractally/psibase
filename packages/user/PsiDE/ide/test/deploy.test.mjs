import test from "node:test";
import assert from "node:assert/strict";
import {
  cp,
  mkdir,
  mkdtemp,
  writeFile,
  readFile,
  symlink,
  link,
  rm,
  stat,
} from "node:fs/promises";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { deploy } from "../deploy.mjs";

const base = dirname(fileURLToPath(import.meta.url));
const cid = "bafybeihmj5hb5uuyiwdtxhamrotazxcwcbkfyxvb62xzmo5jar4ox6vb4u";
const folder = "/headcount-stage-v1";
async function recordedCalls(history) {
  return (await readFile(history, "utf8"))
    .trim()
    .split("\n")
    .map((x) => JSON.parse(x));
}
async function setup(t, variant) {
  const tmp = await mkdtemp(join(base, "test-"));
  t.after(() => rm(tmp, { recursive: true, force: true }));
  const dir = join(tmp, "release");
  const psibase = join(tmp, "mock-psibase.cjs");
  const history = join(tmp, "calls");
  const sign = join(tmp, "private key.pem");
  const input = join(tmp, "stdin");
  await cp(join(base, "fixture"), dir, { recursive: true });
  await writeFile(sign, "mock-secret");
  // Replay actual deterministic CLI output. Never let a mock call the network.
  const recording = variant === "again" ? "upload-again.out" : "upload.out";
  let staged = (await readFile(join(base, recording), "utf8")).replace(
    "/fixture",
    dir,
  );
  if (variant === "missing") staged = staged.split("\n").slice(1).join("\n");
  if (variant === "wrong-size")
    staged = staged.replace("196 bytes", "197 bytes");
  if (variant === "bad-cid")
    staged = staged.replaceAll(cid, cid.slice(0, -1) + "b");
  if (variant === "wrong-end")
    staged = staged.replace(
      "is now folder " + cid,
      "is now folder " + cid.slice(0, -1) + "a",
    );
  await writeFile(
    psibase,
    `#!/usr/bin/env node
const fs = require("node:fs");
const args=process.argv.slice(2),variant=${JSON.stringify(variant)};
fs.appendFileSync(${JSON.stringify(history)},JSON.stringify(args)+"\\n");
console.error("mock-secret");
if(args[0]==="files"&&args[1]==="upload"){
    if(variant==="failed-upload")process.exit(7);
    if(variant==="swap")fs.symlinkSync(${JSON.stringify(sign)},args.at(-1)+"/site/bad-link");
    process.stdout.write(${JSON.stringify(staged)});
}else if(args[0]==="push"){
    fs.writeFileSync(${JSON.stringify(input)},fs.readFileSync(0));
    if(variant==="denied")process.exit(6);
}else process.exit(12);
`,
    { mode: 0o700 },
  );
  return {
    dir,
    tmp,
    input,
    history,
    opts: {
      node: "http://tix31.localhost/",
      account: "headcount",
      folder,
      proxy: "unix:/demo/socket",
      psibase,
      sign,
    },
  };
}

test("dry run names the App Store step, without process, credentials or CID", async (t) => {
  const { dir, history, opts } = await setup(t);
  const report = await deploy(dir, opts);
  assert.equal(report.dryRun, true);
  assert.deepEqual(report.steps, ["upload", "appstore.release"]);
  assert.match(report.scope, /Local site checks/);
  assert.equal(report.files, 3);
  assert.equal(report.cid, undefined);
  assert.ok(!JSON.stringify(report).includes("private"));
  await assert.rejects(stat(history));
});
for (const variant of ["staged", "again"])
  test(
    "original local CLI output " +
      variant +
      " binds a single App Store release to its CID",
    async (t) => {
      const { dir, tmp, input, history, opts } = await setup(t, variant);
      const ca = join(tmp, "certificate.pem");
      const result = await deploy(dir, { ...opts, dryRun: false, ca });
      const calls = await recordedCalls(history);
      const common = [
        "--api",
        opts.node,
        "--proxy",
        opts.proxy,
        "--ca",
        ca,
        "--sign-account",
        opts.account,
        "--sign",
        opts.sign,
      ];
      assert.deepEqual(calls, [
        [
          "files",
          "upload",
          ...common,
          "--sender",
          "headcount",
          "--to",
          folder,
          dir,
        ],
        ["push", ...common, "-"],
      ]);
      assert.deepEqual(JSON.parse(await readFile(input)), [
        {
          sender: "headcount",
          service: "appstore",
          method: "release",
          data: { folder, expected: cid },
        },
      ]);
      assert.equal(result.cid, cid);
      assert.ok(!JSON.stringify(result).includes("private"));
    },
  );
test("upload and release pass one account for multiple signing keys", async (t) => {
  const { dir, tmp, opts, history } = await setup(t);
  const second = join(tmp, "second.pem");
  await writeFile(second, "another-mock-secret");
  await deploy(dir, { ...opts, dryRun: false, sign: [opts.sign, second] });
  const calls = await recordedCalls(history);
  assert.equal(calls.length, 2);
  for (const args of calls) {
    const signing = args.flatMap((arg, i) =>
      arg === "--sign-account" || arg === "--sign" ? [arg, args[i + 1]] : [],
    );
    assert.deepEqual(signing, [
      "--sign-account",
      opts.account,
      "--sign",
      opts.sign,
      "--sign",
      second,
    ]);
  }
});
test("unsigned deployment never requests key lookup", async (t) => {
  const { dir, opts, history } = await setup(t);
  await deploy(dir, { ...opts, dryRun: false, sign: undefined });
  const calls = await recordedCalls(history);
  assert.equal(calls.length, 2);
  for (const args of calls) {
    assert.ok(!args.includes("--sign-account"));
    assert.ok(!args.includes("--sign"));
  }
});
test("invalid accounts, folders, credentials, sockets and endpoints fail locally", async (t) => {
  const { dir, opts, history } = await setup(t);
  for (const bad of [
    { folder: "/" },
    { folder: "versions/r1" },
    { folder: "--flag" },
    { folder: "/site" },
    { folder: "a".repeat(256) },
    { folder: "/../path" },
    { account: null },
    { account: "other" },
    { account: "demo+1" },
    { node: "https://user:secret@example" },
    { sign: join(dir, "profile.json") },
    { proxy: "unix://remote/socket" },
    { proxy: "unix:/path#token" },
  ]) {
    await assert.rejects(
      deploy(dir, { ...opts, dryRun: false, ...bad }),
      (e) => !e.message.includes("secret"),
    );
  }
  await assert.rejects(stat(history));
});
test("links rejected before first call", async (t) => {
  const { dir, tmp, opts, history } = await setup(t);
  await symlink(dir, join(tmp, "link"));
  await assert.rejects(deploy(join(tmp, "link"), { ...opts, dryRun: false }));
  for (const fn of [symlink, link]) {
    await fn(opts.sign, join(dir, "site/index-copy"));
    await assert.rejects(deploy(dir, { ...opts, dryRun: false }), /links/);
    await rm(join(dir, "site/index-copy"));
  }
  await assert.rejects(stat(history));
});
for (const variant of [
  "missing",
  "wrong-size",
  "bad-cid",
  "wrong-end",
  "swap",
  "failed-upload",
  "denied",
])
  test("fail closed on " + variant, async (t) => {
    const { dir, opts, history } = await setup(t, variant);
    await assert.rejects(
      deploy(dir, { ...opts, dryRun: false }),
      (e) =>
        !e.message.includes("secret") &&
        (variant !== "denied" || e.message.includes("appstore.release")),
    );
    const calls = await recordedCalls(history);
    assert.deepEqual(
      calls.map((c) => c.slice(0, 2)),
      variant === "denied"
        ? [
            ["files", "upload"],
            ["push", "--api"],
          ]
        : [["files", "upload"]],
    );
  });
test("reject any server files and any declared server code even if absent", async (t) => {
  const { dir, opts, history } = await setup(t);
  const attempt = () => deploy(dir, { ...opts, dryRun: false });
  await mkdir(join(dir, "server"));
  await writeFile(
    join(dir, "server/service.wasm"),
    Buffer.from([0, 97, 115, 109, 1, 0, 0, 0]),
  );
  await assert.rejects(attempt(), /sites only/);
  await rm(join(dir, "server"), { recursive: true });
  await writeFile(
    join(dir, "psibase.json"),
    JSON.stringify({
      account: "headcount",
      code: { "server/service.wasm": "" },
    }),
  );
  await assert.rejects(attempt(), /sites only/);
  await assert.rejects(stat(history));
});
