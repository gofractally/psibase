// Run with node --test owner.test.mjs. No node, network listener or saved keys required.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { createHash, ECDH, generateKeyPairSync } from "node:crypto";
import { mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const exec = promisify(execFile);
const script = fileURLToPath(new URL("./owner.mjs", import.meta.url));
const authority = "test.invalid:9443";
const chain = "a".repeat(64);
const account = "test-owner";

function fixture(namedCurve) {
  const { publicKey } = generateKeyPairSync("ec", { namedCurve });
  const der = publicKey.export({ type: "spki", format: "der" });
  const width = namedCurve === "secp384r1" ? 48 : 32;
  const start = der.length - (2 * width + 1);
  // These curves use single-byte lengths for the sequence and bit string.
  const compressed = Buffer.concat([
    der.subarray(0, start),
    ECDH.convertKey(der.subarray(start), namedCurve, undefined, undefined, "compressed"),
  ]);
  compressed[1] -= width;
  compressed[start - 2] -= width;
  const verifier = {
    secp256k1: "verify-k1", prime256v1: "verify-r1", secp384r1: "verify-384",
  }[namedCurve];
  return {
    pem: { key: publicKey.export({ type: "spki", format: "pem" }), verifier, seq: 0 },
    full: { key: der.toString("hex"), verifier, seq: 0 },
    compressed: { key: compressed.toString("hex"), verifier, seq: 0 },
  };
}

test("enroll the owner from a trusted local node", async t => {
  const dir = await mkdtemp(join(tmpdir(), "psibase-owner-"));
  const socket = join(dir, "node.sock");
  const destination = join(dir, "owner.json");
  const r1 = fixture("prime256v1");
  const k1 = fixture("secp256k1");
  const other = fixture("prime256v1");
  const p384 = fixture("secp384r1");
  const baseline = {
    state: "normal", owner: r1.full, active: other.pem, account, priorOwners: [],
  };
  let reply;
  const server = createServer(async (req, res) => {
    let query = "";
    for await (const part of req) query += part;
    assert.equal(req.method, "POST");
    assert.equal(req.url, "/graphql");
    assert.equal(req.headers.authorization, undefined);
    const data = reply(req.headers.host, query);
    if (data === null) {
      res.writeHead(302, { location: "https://test.invalid/" }).end();
    } else {
      res.writeHead(200, { "content-type": "application/json" });
      res.end(JSON.stringify({ data }));
    }
  });
  t.after(async () => {
    if (server.listening) await new Promise(resolve => server.close(resolve));
    await rm(dir, { recursive: true, force: true });
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject).listen(socket, resolve);
  });

  // Subtests share a local server. Each CLI invocation gets its own responses.
  const check = (title, options = {}, error) => t.test(title, async () => {
    const row = { ...baseline, ...options.row };
    let heads = 0;
    let records = 0;
    reply = (host, query) => {
      if (options.redirect) return null;
      if (host === "merkle.test.invalid") {
        return { identity: { chain, head: 10, irreversible: 8, ...(heads++ ? options.last : {}) } };
      }
      assert.ok(query.includes(JSON.stringify(account)));
      if (host === "accounts.test.invalid") {
        return { getAccount: { accountNum: account, authService: "auth-sig", ...options.account } };
      }
      assert.equal(host, "auth-sig.test.invalid");
      return { account: records++ ? { ...row, ...options.again } : row };
    };
    await rm(destination, { force: true });
    if (options.exists) await writeFile(destination, "keep");
    const args = [script, socket, options.authority ?? authority, account, destination];
    if (error) {
      await assert.rejects(exec(process.execPath, args), { stderr: error });
      if (options.exists) assert.equal(await readFile(destination, "utf8"), "keep");
      else await assert.rejects(stat(destination), { code: "ENOENT" });
      return;
    }
    const { stdout } = await exec(process.execPath, args);
    const { key, verifier, seq } = row.owner;
    const spki = options.expected ?? key;
    const fingerprint = createHash("sha256").update(Buffer.from(spki, "hex")).digest("hex");
    assert.ok(stdout.includes(fingerprint));
    assert.equal(heads, 2);
    assert.equal(records, 2);
    assert.equal((await stat(destination)).mode & 0o777, 0o600);
    assert.deepEqual(JSON.parse(await readFile(destination, "utf8")), {
      format: 1, authority, chain, account, verifier, seq: String(seq), spki,
    });
  });

  for (const keys of [r1, k1]) {
    for (const encoding of ["compressed", "full", "pem"]) {
      const owner = keys[encoding];
      await check(owner.verifier + " " + encoding, {
        row: { owner }, expected: encoding === "pem" ? keys.full.key : owner.key,
      });
    }
  }
  await check("different active verifier", { row: { active: p384.compressed } });
  const withSequence = seq => ({ row: { owner: { ...r1.full, seq } } });
  await check("maximum uint64 owner sequence", withSequence("18446744073709551615"));
  await check("oversized sequence", withSequence("18446744073709551616"), /sequence/);
  await check("same point, different encodings", { row: { active: r1.compressed } }, /distinct/);
  await check("active key was an owner", {
    row: { priorOwners: [k1.full, other.compressed] },
  }, /earlier owner/);
  await check("unsupported owner", { row: { owner: p384.full } }, /Unsupported/);
  await check("wrong verifier", {
    row: { owner: { ...r1.full, verifier: "verify-k1" } },
  }, /Unsupported/);
  await check("trailing bytes", {
    row: { owner: { ...r1.full, key: r1.full.key + "00" } },
  }, /canonical/);
  await check("another account", { account: { accountNum: "other" } }, /auth-sig/);
  await check("another auth service", { account: { authService: "auth-delg" } }, /auth-sig/);
  for (const state of ["paused", "frozen"]) {
    await check(state + " account", { row: { state } }, /normal/);
  }
  await check("owner replaced", { again: { owner: k1.full } }, /keys changed/);
  await check("active replaced", { again: { active: k1.full } }, /keys changed/);
  await check("different chain", { last: { chain: "b".repeat(64) } }, /chain changed/);
  await check("lower height", { last: { head: 9 } }, /chain changed/);
  await check("port zero", { authority: "test.invalid:0" }, /canonical/);
  await check("web URL", { authority: "https://test.invalid" }, /canonical/);
  await check("refuse redirects", { redirect: true }, /Failed to read/);
  await check("no overwrite", { exists: true }, /EEXIST/);
});
