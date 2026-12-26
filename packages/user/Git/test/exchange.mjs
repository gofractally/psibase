// node test/exchange.mjs CLPSI GIT_SITE PSIDE_SITE [VAULT_SIGNED_CHECKOUT]
// Executes the installed app commands and inter-plugin route in a local
// network-free CLI home. No test runs against the user's actual account.
import { execFileSync } from "node:child_process";
import { strict as assert } from "node:assert";
import { mkdtemp, rm, writeFile, readFile } from "node:fs/promises";
import { resolve, join } from "node:path";
import { tmpdir } from "node:os";
import {
  commit,
  checkout,
  bundle,
  importGit,
  commitRefs,
} from "../engine/git.mjs";
import { pushGit, fetchGit, base64 } from "../../PsiDE/ide/git-exchange.mjs";
import { pathToFileURL } from "node:url";
const [cli, git, pside, fixture] = process.argv.slice(2).map((p) => resolve(p));
const { verifyCommit } = await import(
  pathToFileURL(join(git, "site/verify.mjs"))
);
const home = await mkdtemp(join(tmpdir(), "git-test-"));
const user = async (user) =>
  writeFile(
    join(home, "session.json"),
    JSON.stringify({
      api: "http://psibase.localhost:1/",
      chain: "b".repeat(64),
      user,
      token: "test-only",
    }),
  );
const invoke = (...args) =>
  execFileSync(
    cli,
    ["--dev", "git=" + git, "--dev", "pside=" + pside, ...args],
    {
      encoding: "utf8",
      stdio: "pipe",
      env: { ...process.env, CLPSI_HOME: home },
    },
  ).trim();
const ask = async (req) =>
  JSON.parse(
    JSON.parse(
      invoke(
        "call",
        "pside",
        "git_repo",
        JSON.stringify({ request: JSON.stringify(req) }),
      ),
    ),
  );
const owner = async (req) =>
  JSON.parse(invoke("git", "repo", JSON.stringify(req)));
const native = (...args) =>
  execFileSync("git", args, { cwd: fixture || home, stdio: "pipe" });
const name = "tickets",
  bytes = new TextEncoder().encode("Test source\n");
try {
  await user("alice");
  assert.deepEqual(await ask({ op: "list" }), []);
  invoke("git", "create", name);
  await assert.rejects(ask({ op: "refs", name }));
  await assert.rejects(ask({ op: "create", name: "shadow" }));
  invoke("git", "grant", name, "pside", "read");
  assert.deepEqual(await ask({ op: "list" }), [name]);
  await assert.rejects(
    ask({ op: "grant", name, app: "pside", access: "write" }),
  );
  const repo = await commit(
    new Map([["index.html", bytes]]),
    null,
    "First",
    "Test",
  );
  await assert.rejects(pushGit(ask, name, repo), /write access/);
  invoke("git", "grant", name, "pside", "write");
  await assert.rejects(
    ask({
      op: "put",
      name,
      oid: repo.head,
      kind: "blob",
      data: base64(bytes),
      last: true,
      offset: 0,
    }),
  );
  await pushGit(ask, name, repo);
  const stored = await fetchGit(ask, name, "main");
  assert.equal(stored.head, repo.head);
  assert.deepEqual((await checkout(stored)).get("index.html"), bytes);
  const next = await commit(
    new Map([["index.html", new Uint8Array([66])]]),
    stored,
    "Next",
    "Test",
  );
  await pushGit(ask, name, next);
  const divergent = await commit(
    new Map([["index.html", new Uint8Array([99])]]),
    repo,
    "Other",
    "Test",
  );
  await assert.rejects(pushGit(ask, name, divergent), /diverged/);
  await assert.rejects(
    ask({
      op: "advance",
      name,
      branch: "main",
      expected: repo.head,
      oid: repo.head,
      path: [],
    }),
  );
  await assert.rejects(
    ask({
      op: "advance",
      name,
      branch: "main",
      expected: next.head,
      oid: repo.head,
      path: [next.head],
    }),
  );
  assert.equal((await owner({ op: "refs", name })).refs.main, next.head);
  invoke("git", "grant", name, "pside", "none");
  await assert.rejects(ask({ op: "get", name, oid: next.head, offset: 0 }));
  const app = "pside",
    scoped = "pside/" + name;
  const policy = () => owner({ op: "permissions" });
  const request = (access) => ask({ op: "request", app: "untrusted", access });
  assert.deepEqual(await request("create"), { pending: true });
  assert.deepEqual((await policy()).requests, [
    { app, access: "create", name: "" },
  ]);
  await assert.rejects(ask({ op: "permissions" }));
  await assert.rejects(ask({ op: "allowCreate", app, allow: true }));
  await assert.rejects(ask({ op: "create", name }));
  await owner({ op: "allowCreate", app, allow: true });
  assert.deepEqual((await policy()).requests, []);
  assert.equal((await ask({ op: "create", name })).name, scoped);
  await assert.rejects(ask({ op: "create", name: "other/demo" }));
  await assert.rejects(ask({ op: "create", name: scoped }));
  await assert.rejects(ask({ op: "refs", name }));
  assert.deepEqual(await ask({ op: "list" }), [scoped]);
  assert.deepEqual(await owner({ op: "list" }), [name, scoped]);
  await owner({ op: "allowCreate", app, allow: false });
  await assert.rejects(ask({ op: "create", name: "more" }));
  await pushGit(ask, scoped, repo);
  assert.equal((await fetchGit(ask, scoped, "main")).head, repo.head);
  await owner({ op: "grant", app, name: scoped, access: "none" });
  await assert.rejects(
    ask({ op: "get", name: scoped, oid: repo.head, offset: 0 }),
  );
  assert.deepEqual(await ask({ op: "list" }), []);
  await request("read");
  await owner({ op: "dismiss", app });
  assert.deepEqual((await policy()).requests, []);
  for (const key of [name, "absent"]) {
    assert.deepEqual(await ask({ op: "request", access: "write", name: key }), {
      pending: true,
    });
    assert.deepEqual(await ask({ op: "list" }), []);
  }
  await request("write");
  await owner({ op: "grant", app, name, access: "write" });
  assert.deepEqual((await policy()).requests, []);
  assert.deepEqual(await ask({ op: "list" }), [name]);
  await owner({ op: "grant", app, name, access: "none" });
  console.log(
    "PASS scoped repo creation, owner-only permissions, no name disclosure, independent revocation.",
  );
  await user("bob");
  assert.deepEqual(await owner({ op: "list" }), []);
  await user("alice");
  console.log(
    "PASS Git and PsiDE Wasm, grants, account isolation, hash rejection, incremental fetch, stale refs and divergent histories.",
  );
  if (fixture) {
    const raw = (type, oid) => new Uint8Array(native("cat-file", type, oid));
    const head = native("rev-parse", "HEAD").toString().trim();
    const obj = raw("commit", head),
      v = await verifyCommit(obj);
    assert.equal(v.status, "Valid SSH signature");
    const damaged = obj.slice();
    damaged[damaged.length - 2] ^= 1;
    await assert.rejects(verifyCommit(damaged));
    const info = commitRefs(obj);
    assert.deepEqual(info.parents, []);
    const objects = new Map();
    for (const line of native(
      "rev-list",
      "--objects",
      "--no-object-names",
      head,
    )
      .toString()
      .trim()
      .split("\n")) {
      const kind = native("cat-file", "-t", line).toString().trim();
      objects.set(line, { kind, bytes: raw(kind, line) });
    }
    const entry = {
      ...info,
      oid: head,
      author: "Tester",
      message: "Test",
      epoch: 123,
    };
    const signed = await importGit(null, {
      branch: "signed",
      head,
      commits: new Map([[head, entry]]),
      objects,
    });
    await pushGit(owner, name, signed);
    const copy = await fetchGit(owner, name, "signed");
    assert.deepEqual(copy.objects.get(head).bytes, obj);
    const filename = join(home, "test.bundle");
    await writeFile(filename, await bundle(copy));
    native("clone", "--quiet", filename, join(home, "copy"));
    const publicKey = v.key;
    await writeFile(join(home, "allowed"), "tester " + publicKey + "\n");
    native(
      "-C",
      join(home, "copy"),
      "-c",
      "gpg.ssh.allowedSignersFile=" + join(home, "allowed"),
      "verify-commit",
      head,
    );
    console.log(
      "PASS SSHSIG, tamper rejection, client storage, native Git clone + verify-commit",
      head,
      v.fingerprint,
    );
  }
} finally {
  await rm(home, { recursive: true, force: true });
}
