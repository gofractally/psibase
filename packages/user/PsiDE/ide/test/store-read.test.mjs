import test from "node:test";
import assert from "node:assert/strict";
import { gunzipSync } from "node:zlib";
import { readDeveloper, readStore } from "../store-read.mjs";

const network = "https://apps.example:3443";
const empty = "bafybeiczsscdsbs7ffqz55asqdf3smv6klcw3gofszvwlyarci47bgf354";
const nested = "bafybeia4l6usam3cxusonaix7aizopji5feikqkpj6iwe2xinwkodpf2ey";
const files = new Map();
function pattern(n) {
  const out = new Uint8Array(n);
  for (let i = 0; i < n; i++) out[i] = Math.imul(i, 2654435761) >>> 24;
  return out;
}
const folder = (name, handle, size) => ({
  name,
  handle,
  size,
  kind: "folder",
  encoding: "",
});
function file(name, handle, source, encoding = "") {
  const body = typeof source === "number" ? pattern(source) : source;
  files.set(handle, body);
  return { name, handle, size: body.length, kind: "file", encoding };
}
const small = "bafkreifbkeovuftdf6wrwdeplrzmbzdp4dbybdfpike33lt5yy2v2gufxi";
const three = "bafkreigdmi67f6yvb2fmy334qayxkfmiuh3zzifwx6zvv4pz6rwqijbfsm";
const css = "bafybeide6gcz5wbxpks4cxn2soozggdix76rqkcwztnjkogbhoerkmwyue";
const deep = "bafybeidzdghylczw7qguymrn6eou2pwq3bbvzxi5k7lex6g2qej2l566yu";
const images = "bafybeibfpky77iw2yyfqrk5e6vdmgzoccepzamdpdkxhculeaefa2qk6pq";
// Kubo and ipfs-unixfs-importer reference directory from Ipfs/vectors/folders.json.
const links = new Map([
  [
    nested,
    [
      file(
        "app.js",
        "bafkreia7yxjfhl547jit4v4dozbgovkttat55e7lxe4ujjuwnxqa3kumfm",
        1000,
      ),
      file(
        "big.bin",
        "bafybeicazqphgjf4g4qf4skxzdrp4q4ggibd5eun436hnrf7iftnvy4pde",
        1048577,
      ),
      folder("css", css, 213),
      folder("empty", empty, 4),
      folder("img", images, 110),
      file("index.html", small, 9),
    ],
  ],
  [
    css,
    [
      file("a.css", three, 3),
      folder("deep", deep, 57),
      folder("none", empty, 4),
    ],
  ],
  [
    deep,
    [
      file(
        "b.css",
        "bafkreif4fx4blji3fp65uvflgfdhpejv5zavbiof7zqjl6cqfeyay5nm4a",
        4,
      ),
    ],
  ],
  [
    images,
    [
      file("dot.gif", three, 3),
      file(
        "none.txt",
        "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku",
        0,
      ),
    ],
  ],
  [empty, []],
]);
const app = "bafybeifawy2xqmppzjhaiay2aefq63c3hwm6aro7px6onnzk337njcidym";
const site = "bafybeigq3kylpmgxapsvaz7s3kor3lwy2wgea2jei6ziqqhl7w4kjpcakq";
const source = "bafybeigauuhinhn5kkz2e3ufnrvsxqy5zv2h2uggexfns7bi3edilrckf4";
links.set(app, [
  file(
    "psibase.json",
    "bafkreiboviemu2lyziqjbmv5onrcj3afmcyccjqrtvll4byenc7tqkrqbe",
    new TextEncoder().encode('{"account":"tickets"}'),
  ),
  folder("site", site, 123),
  folder("source", source, 61),
]);
links.set(site, [
  file(
    "app.js",
    "bafkreidjeepmvxzelcjhd3g7qxoh7z65uz4nrsknfc566pzvcrg4jg6zie",
    6,
    "br",
  ),
  file(
    "app.js.a",
    "bafkreih4hvrv666nrhkclddjsnkse7cxvoze6k3yds5jmqidbk5r2jnzpm",
    8,
  ),
]);
links.set(source, [file("a.rs", small, 9)]);
// Public App Store schema and the exact binary query observed on the local
// 0.29.0 development network. Only the equal-length version field varies.
const schema = gunzipSync(
  Buffer.from(
    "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",
    "base64",
  ),
);
const expected =
  "63c2b8f7fe0e689470010000080009000230040000810000001002000000060007007469636b657473";
function page(id, after = "") {
  const all = links.get(id);
  assert.ok(all);
  const start = after ? all.findIndex((e) => e.name === after) + 1 : 0;
  const entries = all.slice(start, start + 2);
  return {
    id,
    count: all.length,
    entries,
    hasNextPage: start + entries.length < all.length,
    endCursor: entries.at(-1)?.name ?? "",
  };
}
function server(t, change = {}) {
  let calls = 0;
  t.mock.method(globalThis, "fetch", async (where, opts) => {
    const url = new URL(where);
    if (change.hosted) {
      assert.equal(url.origin, "https://pside.apps.example:3443");
      assert.equal(opts.credentials, "same-origin");
      const [, app, route] = url.pathname.match(
        /^\/proxy\/(appstore|ipfs)(\/.*)$/,
      );
      url.hostname = app + ".apps.example";
      url.pathname = route;
    } else assert.equal(opts.credentials, "omit");
    assert.equal(opts.redirect, "error");
    assert.equal(opts.referrerPolicy, "no-referrer");
    if (url.hostname === "events.apps.example") {
      assert.equal(url.pathname, "/sql");
      return change.history();
    }
    if (url.hostname === "appstore.apps.example") {
      if (url.pathname === "/pql-schema") return new Response(schema);
      assert.equal(url.pathname, "/pql");
      assert.equal(opts.headers["Content-Type"], "application/octet-stream");
      assert.equal(Buffer.from(opts.body).toString("hex"), expected);
      const version = change.version?.(calls++) ?? app;
      return new Response(
        Buffer.concat([
          Buffer.from(
            "005e0000000400000004000000040000000400000008000000080000000f0000007469636b657473",
            "hex",
          ),
          Buffer.from(version),
        ]),
      );
    }
    assert.equal(url.hostname, "ipfs.apps.example");
    if (change.denied) return new Response("sign in", { status: 401 });
    if (url.pathname === "/pql-schema")
      return new Response(null, { status: 404 });
    if (url.pathname === "/graphql") {
      const query = new TextDecoder().decode(opts.body);
      assert.match(query, /folder\(account:"tickets",path:/);
      const path = query.match(/path:"([^"]+)"/)[1];
      const id = { "/site": app, "/site/site": site, "/site/source": source }[
        path
      ];
      const result = page(id, query.match(/after:"([^"]*)"/)[1]);
      return Response.json({ data: { folder: result } });
    }
    assert.equal(opts.method, "GET");
    const id = url.pathname.split("/ipfs/")[1];
    if (url.searchParams.has("first")) {
      const result = structuredClone(page(id, url.searchParams.get("after")));
      change.listing?.(result);
      return Response.json(result);
    }
    const bytes = files.get(id);
    assert.ok(bytes);
    return new Response(change.file?.(bytes, id) ?? bytes);
  });
}
test("public PQL binds the requested account to the full Files release, preserving .br links", async (t) => {
  server(t);
  const result = await readStore(network, "@tickets");
  assert.equal(result.cid, app);
  assert.deepEqual(
    [...result.files.keys()],
    ["psibase.json", "site/app.js.a", "site/app.js.br", "source/a.rs"],
  );
  assert.deepEqual(result.files.get("site/app.js.br"), pattern(6));
});
test("developer history overlaps the release read and keeps the verified release first", async (t) => {
  let listed = 0, listingsAtStart;
  server(t, {
    version: () => { ++listed; return app; },
    async history() {
      listingsAtStart = listed;
      await new Promise(resolve => setImmediate(resolve));
      return Response.json([{ folder_id: nested, updated: 100 }]);
    },
  });
  const release = await readDeveloper(network, "tickets");
  assert.ok(listingsAtStart < 2);
  assert.equal(listed, 2);
  assert.deepEqual(release.history.map(row => row.version), [app, nested]);
});
test("optional history failure leaves the current release verified", async (t) => {
  server(t, { history: () => new Response(null, { status: 503 }) });
  const messages = [];
  const release = await readDeveloper(network, "tickets", undefined, s => messages.push(s));
  assert.equal(release.cid, app);
  assert.equal(release.history.length, 1);
  assert.ok(messages.some(line => line.includes("history unavailable")));
});
test("matches reference nested UnixFS tree including empty directories, pagination and two chunks", async (t) => {
  server(t);
  const result = await readStore(network, nested);
  assert.equal(result.files.size, 7);
  assert.deepEqual(result.files.get("css/deep/b.css"), pattern(4));
  assert.deepEqual(result.files.get("big.bin"), pattern(1048577));
});
for (const [name, change, reason] of [
  [
    "missing file",
    { file: (_, id) => (id === small ? pattern(8) : undefined) },
    /file size/,
  ],
  [
    "substituted file",
    { file: (_, id) => (id === small ? new Uint8Array(9) : undefined) },
    /File CID mismatch/,
  ],
  [
    "wrong link name",
    {
      listing: (p) => {
        if (p.id === nested && p.entries[0]?.name === "app.js")
          p.entries[0].name = "other.js";
      },
    },
    /Folder CID mismatch/,
  ],
  [
    "bad cursor",
    {
      listing: (p) => {
        p.endCursor = "";
      },
    },
    /pagination/,
  ],
  [
    "traversal path",
    {
      listing: (p) => {
        p.entries[0].name = "..";
      },
    },
    /entry name/,
  ],
  [
    "oversized file",
    {
      listing: (p) => {
        p.entries[0].size = 2 ** 27;
      },
    },
    /64 MiB/,
  ],
])
  test("rejects " + name, async (t) => {
    server(t, change);
    await assert.rejects(readStore(network, nested), reason);
  });
test("a listing-only package cannot attest to a separate site", async (t) => {
  server(t, { version: () => empty });
  await assert.rejects(readStore(network, "tickets"), /listing-only/);
});
test("detects a new App Store version before returning", async (t) => {
  server(t, { version: (i) => (i ? empty : app) });
  await assert.rejects(readStore(network, "tickets"), /changed during/);
});
test("reports a private Files service without requesting credentials", async (t) => {
  server(t, { denied: true });
  await assert.rejects(readStore(network, "tickets"), /401/);
});
test("rejects userinfo, paths, remote HTTP and malformed accounts before fetching", async (t) => {
  const stub = t.mock.method(globalThis, "fetch", () => {
    throw Error("network");
  });
  for (const host of [
    "https://a:b@apps.example",
    "https://apps.example/unsafe",
    "http://apps.example",
  ])
    await assert.rejects(readStore(host, "@tickets"), /HTTPS/);
  await assert.rejects(
    readStore(network, '@tickets")'),
    /account or a folder CID/,
  );
  assert.equal(stub.mock.callCount(), 0);
});

test("same-origin hosted reads use the app proxy without forwarding credentials to other origins", async (t) => {
  const original = Object.getOwnPropertyDescriptor(globalThis, "location");
  t.after(() => {
    if (original) Object.defineProperty(globalThis, "location", original);
    else delete globalThis.location;
  });
  globalThis.location = { origin: "https://pside.apps.example:3443" };
  const options = { hosted: true };
  server(t, options);
  assert.equal((await readStore(network, "@tickets")).cid, app);
  assert.equal((await readStore(network, nested)).cid, nested);
  globalThis.location = { origin: "https://pside.other.example:3443" };
  options.hosted = false;
  assert.equal((await readStore(network, "tickets")).cid, app);
});
