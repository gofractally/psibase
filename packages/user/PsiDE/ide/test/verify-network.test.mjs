// An ephemeral local App Store and Files endpoint, with a 0.29.0 PQL schema.
// The fixture pins folder IDs and sizes produced by ipfs_core::build_folders
// for this exact source and build. No signer or running node is required.
// CLPSI_VERIFY_BIN=/path/to/clpsi also tests the native CLI boundary.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { lookup } from "node:dns/promises";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { join, resolve } from "node:path";
import { gunzipSync } from "node:zlib";
import { home } from "../host.mjs";
import { buildWithArtifacts, withSource } from "../verify.mjs";

const fixture = JSON.parse(
  await readFile(new URL("./verify-store.json", import.meta.url)),
);
const schema = gunzipSync(Buffer.from(fixture.appstore, "base64"));
// Captured App Store card answer with seven-character account and folder CID.
const listing = Buffer.concat([
  Buffer.from(
    "005e0000000400000004000000040000000400000008000000080000000f000000",
    "hex",
  ),
  Buffer.from("samples" + fixture.root),
]);
const exec = promisify(execFile);

test("rebuild a listed source snapshot and refuse a substituted Files response", async (t) => {
  for (const name of ["appstore.localhost", "ipfs.localhost"]) {
    const addrs = await lookup(name, { all: true }).catch(() => []);
    if (
      !addrs.some((a) => a.address === "127.0.0.1") ||
      !addrs.every((a) => a.address === "127.0.0.1" || a.address === "::1")
    )
      return t.skip("Needs *.localhost on IPv4 loopback.");
  }
  const source = new Map(
    [
      ["pside.json", '{"name":"Samples","entry":"src/main.js"}'],
      ["release/psibase.json", '{"account":"samples"}'],
      [
        "index.html",
        '<html><head></head><body><script src="/src/main.js"></script></body></html>',
      ],
      ["src/main.js", 'document.title="Samples"'],
    ].map(([key, value]) => [key, new TextEncoder().encode(value)]),
  );
  const bundle = withSource(source, (await buildWithArtifacts(source)).files);
  let substitute = false,
    reads = 0,
    serverError;
  const server = createServer(async (req, res) => {
    try {
      const host = req.headers.host.split(".")[0],
        chunks = [];
      for await (const chunk of req) chunks.push(chunk);
      const body = Buffer.concat(chunks);
      assert(!req.headers.cookie && !req.headers.authorization);
      if (host === "appstore") {
        if (req.url === "/pql-schema") return res.end(schema);
        assert.equal(req.url, "/pql");
        assert.equal(body.subarray(-7).toString(), "samples");
        reads++;
        return res.end(listing);
      }
      assert.equal(host, "ipfs");
      if (req.url === "/pql-schema") {
        res.statusCode = 404;
        return res.end();
      }
      if (req.url === "/graphql") {
        const path = body.toString().match(/path:\s*"([^"]+)"/)?.[1];
        assert(path.startsWith("/site"));
        let id = fixture.root;
        for (const name of path.split("/").slice(2))
          id = fixture.links[id].find((row) => row[0] === name)[2];
        const entries = fixture.links[id].map(([name, kind, handle, size]) => ({
          name,
          kind,
          handle,
          size,
          encoding: "",
        }));
        res.setHeader("content-type", "application/json");
        return res.end(
          JSON.stringify({
            data: {
              folder: {
                id,
                count: entries.length,
                hasNextPage: false,
                endCursor: entries.at(-1).name,
                entries,
              },
            },
          }),
        );
      }
      assert(req.url.startsWith("/ipfs/"));
      const path = fixture.files[req.url.slice(6)];
      const bytes = Buffer.from(bundle.get(path));
      if (substitute && path === "site/app.js") bytes[0] ^= 1;
      return res.end(bytes);
    } catch (err) {
      serverError = err;
      res.statusCode = 500;
      res.end();
    }
  });
  await new Promise((ok, fail) =>
    server.once("error", fail).listen(0, "127.0.0.1", ok),
  );
  t.after(() => {
    server.closeAllConnections();
    server.close();
  });
  const endpoint = "http://localhost:" + server.address().port;
  const args = [
    "verify",
    "@samples",
    "--network",
    endpoint,
    "--report",
    "json",
  ];
  const commands = [[process.execPath, join(home, "pside.mjs"), ...args]];
  if (process.env.CLPSI_VERIFY_BIN)
    commands.push([
      resolve(process.env.CLPSI_VERIFY_BIN),
      "pside",
      ...args,
      "--sdk",
      home,
    ]);
  for (const [cmd, ...argv] of commands) {
    const check = () => exec(cmd, argv, { timeout: 30000 });
    reads = 0;
    substitute = false;
    const report = JSON.parse((await check()).stdout);
    assert.equal(serverError, undefined);
    assert.equal(report.status, "verified");
    assert.equal(report.cid, fixture.root);
    assert.equal(reads, 2);
    substitute = true;
    await assert.rejects(
      check(),
      (e) =>
        e.code === 1 &&
        JSON.parse(e.stdout).summary.includes("File CID mismatch"),
    );
    assert.equal(serverError, undefined);
  }
});
