import { test } from "node:test";
import assert from "node:assert/strict";
import { createProject, localInput } from "../project.mjs";
import { profile, checkSDK } from "../provenance.mjs";
import { execFileSync } from "node:child_process";
import { mkdtemp, rm, writeFile, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fingerprint } from "../files.mjs";
import { home, readTree, createTree } from "../host.mjs";
const decode = (bytes) => new TextDecoder().decode(bytes);
for (const [kind, language, module] of [
  ["react", "web", null],
  ["rust", "rust", "services/my_7_app.rs"],
  ["cpp", "cpp", "services/my_7_app.cpp"],
]) {
  test("starter " + kind + " has the right inputs", async () => {
    const account = module ? "my-7-app" : "hall";
    const p = await createProject(account, kind);
    assert.equal(profile(p), language);
    const read = (path) => JSON.parse(decode(p.get(path)));
    assert.equal(
      read(module ? "psibase.json" : "release/psibase.json").account,
      account,
    );
    const placeholder = /__(?:ACCOUNT|MODULE|APP)__/;
    for (const [path, bytes] of p) {
      assert.doesNotMatch(path, placeholder);
      assert.doesNotMatch(decode(bytes), placeholder, path);
    }
    assert.deepEqual([...p.keys()], [...p.keys()].sort());
    const paths = module
      ? [
          module,
          "ui/My7App.tsx",
          "ui/style.css",
          "ui/index.html",
          "ui/_csp",
          "appstore/listing.md",
          "appstore/profile.json",
          "appstore/terms.md",
          "appstore/icon.svg",
          "appstore/banner.svg",
          "appstore/screenshots/screenshot-1.jpg",
          "tests/listing.test.mjs",
          "tests/project.test.mjs",
          "tests/ui.json",
        ]
      : [
          "src/main.tsx",
          "release/appstore/listing.md",
          "release/appstore/img/icon.svg",
          "release/appstore/img/banner.svg",
          "release/appstore/img/screenshot-1.jpg",
          "test/listing.test.mjs",
          "release/terms-of-service.md",
          "test/project.test.mjs",
        ];
    for (const path of ["README.md", "AGENTS.md", ...paths])
      assert(p.has(path), path);
    assert.match(decode(p.get("AGENTS.md")), /Home iframe/);
    const entry = decode(p.get(read("pside.json").entry));
    assert.match(entry, /<h1>/);
    assert.doesNotMatch(entry, /<header>.*(?:Dinner planner|Round tables|Launch checklist)/s);
    if (module) {
      const manifest = read("pside.json");
      assert.equal(manifest.entry, "ui/My7App.tsx");
      assert.equal(manifest[language], module);
      assert.equal(manifest.artifacts[0].source, module);
      assert.deepEqual(manifest.components, [
        { role: "module", account, language, source: module, dependencies: [] },
        {
          role: "ui",
          account,
          language: "tsx",
          source: manifest.entry,
          dependencies: [],
        },
      ]);
      assert(![...p.keys()].some((path) => /^(src|release|test)\//.test(path)));
    }
    assert.equal(
      decode(p.get("pside.lock")),
      decode(await localInput("sdk/" + language + ".lock")),
    );
  });
}
test("do not load unrecognized project names or templates", async () => {
  for (const account of [
    "x-foo",
    "../x",
    "Y",
    "test--app",
    "myapp-",
    "",
    "a".repeat(25),
  ])
    await assert.rejects(createProject(account));
  await assert.rejects(createProject("alpha", "../bad"));
});
test("a change to a compiler input requires a different lock", async () => {
  const files = await createProject("hall");
  await checkSDK(files);
  await assert.rejects(
    checkSDK(files, (name) =>
      name === "engine.mjs" ? new Uint8Array([55]) : localInput(name),
    ),
    /differs/,
  );
});
test("a release binds the committed source and a fresh rebuild", async (t) => {
  const tmp = await mkdtemp(join(tmpdir(), "pside-release-"));
  t.after(() => rm(tmp, { force: true, recursive: true }));
  const src = join(tmp, "hall"),
    out = join(tmp, "out"),
    record = out + ".pside.json";
  await createTree(src, await createProject("hall"));
  const run = (program, args) =>
    execFileSync(program, args, {
      cwd: tmp,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
  const git = (...args) => run("git", ["-C", src, ...args]);
  const cli = (...args) =>
    run(process.execPath, [join(home, "pside.mjs"), ...args]);
  git("init", "-q", "--object-format=sha1", "-b", "main");
  git("add", ".");
  git(
    "-c",
    "user.name=Test",
    "-c",
    "user.email=test@localhost",
    "-c",
    "core.hooksPath=/dev/null",
    "commit",
    "-qm",
    "Start",
    "--no-gpg-sign",
  );
  cli("build", src, "--out", out, "--release");
  assert.match(cli("verify", src, "--record", record), /Matched commit/);
  const r = JSON.parse(await readFile(record, "utf8"));
  assert.equal(r.source.commit, git("rev-parse", "HEAD").trim());
  const all = await readTree(out);
  assert.equal(r.release, await fingerprint(all));
  const legacy = {
    ...r,
    release: await fingerprint(
      new Map([...all].filter(([path]) => !path.startsWith("source/"))),
    ),
  };
  await writeFile(record, JSON.stringify(legacy));
  assert.match(cli("verify", src, "--record", record), /Matched commit/);
  r.release = "0".repeat(64);
  await writeFile(record, JSON.stringify(r));
  assert.throws(() => cli("verify", src, "--record", record), /differs/);
  await writeFile(join(src, "README.md"), "uncommitted");
  const edited = join(tmp, "edited");
  assert.match(
    cli("build", src, "--out", edited, "--release"),
    /No Git record/,
  );
  assert.equal(
    await readFile(join(edited, "source/README.md"), "utf8"),
    "uncommitted",
  );
  await assert.rejects(readFile(edited + ".pside.json"), { code: "ENOENT" });
});
