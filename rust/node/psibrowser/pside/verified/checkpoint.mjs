// Operator tool. Only run on an independently trusted, synchronized producer
// or observer. This does not accept release hashes supplied by a web page.
import { request, Agent } from "node:http";
import { writeFile, readFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { strict as assert } from "node:assert";
const [socketPath, authority, inventory, destination, witness] =
  process.argv.slice(2);
assert(
  witness && socketPath.startsWith("/"),
  "checkpoint.mjs SOCKET DOMAIN[:PORT] INVENTORY OUTPUT WITNESS",
);
import {
  accountName,
  accountNumberFromString,
} from "../../../../../packages/shared-ui/lib/account-codec.ts";
const agent = new Agent({ keepAlive: true, maxSockets: 2 });
const host = authority.split(":")[0];
assert(/^[a-z0-9.-]+$/.test(host));
let requests = 0,
  bytes = 0;
async function read(service, path, fields) {
  requests++;
  return new Promise((resolve, reject) => {
    const r = request(
      {
        socketPath,
        path,
        agent,
        method: fields ? "POST" : "GET",
        headers: {
          host: service + "." + host,
          "Content-Type": "application/json",
          "X-Psibase-Local": "1",
        },
        signal: AbortSignal.timeout(12000),
      },
      (res) => {
        const parts = [];
        let n = 0;
        res.on("data", (x) => {
          if ((n += x.length) > 4194304)
            res.destroy(Error("Response too large"));
          else parts.push(x);
        });
        res.on("error", reject).on("end", () => {
          bytes += n;
          if (res.statusCode !== 200)
            reject(Error(path + " " + res.statusCode));
          else resolve(Buffer.concat(parts));
        });
      },
    );
    r.on("error", reject);
    r.end(fields ? JSON.stringify({ query: "{" + fields + "}" }) : undefined);
  });
}
async function query(service, fields) {
  const result = JSON.parse(await read(service, "/graphql", fields));
  if (!result.data || result.errors)
    throw Error(JSON.stringify(result.errors).slice(0, 400));
  return result.data;
}
const pin = async () =>
  (await query("merkle", "identity{chain irreversible head}")).identity;
const { chain, irreversible: height } = await pin();
const profile = {
  format: 1,
  authority,
  chain,
  height,
  witness,
  sites: {},
  codes: {},
  policy: {},
  linkage: {},
};
// Use the trusted node's retained deployment events. A network whose history
// is pruned must supply its authoritative complete inventory instead.
async function discover() {
  const sites = new Set(),
    codes = new Set();
  let before = height + 1;
  for (;;) {
    const {
      merkleEventBlocks: { scanned, blocks },
    } = await query(
      "explorer",
      "merkleEventBlocks(before:" +
        before +
        ",maxBlocks:2500){blocks{blockNum}scanned{first last hasOlder}}",
    );
    assert(scanned.last === before - 1 && scanned.first < before);
    for (let i = 0; i < blocks.length; i += 16) {
      const batch = blocks.slice(i, i + 16);
      const res = await query(
        "merkle",
        batch
          .map(
            ({ blockNum: b }) =>
              "b" + b + ":blockEvents(block:" + b + "){emitter key}",
          )
          .join(" "),
      );
      for (const events of Object.values(res)) {
        assert(events.length, "Missing retained events");
        for (const { emitter, key } of events) {
          if (!["ipfs", "setcode"].includes(emitter)) continue;
          assert(/^[0-9a-f]{16}$/i.test(key));
          const id = Buffer.from(key, "hex").readBigUInt64LE();
          const name = accountName(id);
          assert.equal(accountNumberFromString(name), id);
          (emitter === "ipfs" ? sites : codes).add(name);
        }
      }
    }
    before = scanned.first;
    if (!scanned.hasOlder) {
      assert.equal(before, 2, "Incomplete event history");
      break;
    }
  }
  return { sites: [...sites].sort(), codes: [...codes].sort() };
}
const { sites, codes } =
  inventory === "auto"
    ? await discover()
    : JSON.parse(await readFile(inventory));
// A hashed account number round-trips to a #literal. WebKit and DNS
// use its registered spelling. Verify the resolution against the event key.
for (const list of [sites, codes]) {
  for (const [i, name] of list.entries()) {
    if (!name.startsWith("#")) continue;
    const { getAccount } = await query(
      "accounts",
      "getAccount(accountName:" + JSON.stringify(name) + "){accountNum}",
    );
    const real = getAccount?.accountNum;
    assert(
      real &&
        !real.startsWith("#") &&
        accountNumberFromString(name) === accountNumberFromString(real),
    );
    list[i] = real;
  }
  assert.equal(list.length, new Set(list).size);
}
const digest = (cid) => {
  const chars = "abcdefghijklmnopqrstuvwxyz234567";
  assert(/^b[a-z2-7]{58}$/.test(cid));
  const result = [];
  let whole = 0,
    bits = 0;
  for (const c of cid.slice(1)) {
    whole = (whole << 5) | chars.indexOf(c);
    bits += 5;
    if (bits >= 8) {
      result.push((whole >>> (bits - 8)) & 255);
      bits -= 8;
    }
  }
  return Buffer.from(result).subarray(4).toString("hex");
};
const directory = new Map();
async function entries(id) {
  if (directory.has(id)) return directory.get(id);
  const children = [];
  let next = "";
  do {
    const page = JSON.parse(
      await read("ipfs", "/ipfs/" + id + "?first=200" + next),
    );
    assert.equal(page.id, id);
    children.push(...page.entries);
    next = page.hasNextPage
      ? "&after=" + encodeURIComponent(page.endCursor)
      : "";
    assert(children.length <= page.count && (!next || page.entries.length));
  } while (next);
  directory.set(id, children);
  return children;
}
const stats = new Map();
async function walk(id, base, site, depth = 0) {
  assert(depth <= 16);
  const contents = await entries(id);
  if (contents.length === 0 && base) site.empty.push(base);
  const missing = contents.filter(
    (e) => e.kind === "file" && !stats.has(e.handle),
  );
  for (let i = 0; i < missing.length; i += 512) {
    const keys = missing.slice(i, i + 512).map((e) => e.handle);
    const { stat } = await query(
      "ipfs",
      "stat(handles:" + JSON.stringify(keys) + "){stored size tsize}",
    );
    assert.equal(keys.length, stat.length);
    stat.forEach((s, j) => {
      assert(s.stored);
      stats.set(keys[j], s);
    });
  }
  for (const e of contents) {
    const path = base + "/" + e.name;
    if (e.kind === "folder") {
      await walk(e.handle, path, site, depth + 1);
      continue;
    }
    const st = stats.get(e.handle);
    assert(st && st.size === e.size && ["", "br"].includes(e.encoding));
    const name = path + (e.encoding === "br" ? ".br" : "");
    site.files.push([name, e.handle, st.size, st.tsize]);
    if (
      (/^\/(site\/)?_(csp|csp-paths|spa|routes|immutable\.txt)(\.br)?$/.test(
        name,
      ) ||
        name === "/appstore/img/icon.svg.br" ||
        (name === "/psibase.json" && st.size <= 1048576)) &&
      !profile.policy[e.handle]
    ) {
      const data = await read("ipfs", "/ipfs/" + e.handle);
      assert(data.length <= 1048576);
      profile.policy[e.handle] = data.toString("base64");
    }
  }
}
const proof = async (account, emitter) => {
  const key = Buffer.alloc(8);
  key.writeBigUInt64LE(accountNumberFromString(account));
  const r = JSON.parse(
    (
      await query(
        "merkle",
        'proof(emitter:"' + emitter + '",key:"' + key.toString("hex") + '")',
      )
    ).proof,
  );
  assert(
    r.chain === chain && r.leaf.emitter === emitter && r.block.number <= height,
  );
  return r;
};
try {
  for (const name of sites) {
    const receipt = await proof(name, "ipfs");
    const { resolve } = await query(
      "ipfs",
      "resolve(account:" +
        JSON.stringify(name) +
        ',folder:"",path:"/site"){handle}',
    );
    if (!resolve) {
      assert(/^0+$/.test(receipt.leaf.value.slice(16)));
      continue;
    }
    const id = resolve.handle;
    assert.equal(digest(id), receipt.leaf.value.slice(16));
    const site = { receipt, files: [], empty: [] };
    await walk(id, "", site);
    profile.sites[name] = site;
    console.log(name, site.files.length);
  }
  for (const name of codes) profile.codes[name] = await proof(name, "setcode");
  // Legacy Supervisor resolves import aliases before instantiating code. Treat
  // those maps as operator policy, not data that the file server may choose.
  const apps = Object.keys(profile.sites).filter((x) => !x.startsWith("#"));
  for (let i = 0; i < apps.length; i += 12) {
    const group = apps.slice(i, i + 12);
    const rows = await query(
      "dyn-ld",
      group
        .map(
          (a, j) =>
            "d" +
            j +
            ":depsFor(service:" +
            JSON.stringify(a) +
            "){deps{name service}}",
        )
        .join(" "),
    );
    group.forEach((a, j) => {
      profile.linkage[a] = rows["d" + j];
    });
  }
  const end = await pin();
  assert(end.chain === chain && end.irreversible >= height);
  for (const name of Object.keys(profile.sites))
    assert.deepEqual(await proof(name, "ipfs"), profile.sites[name].receipt);
  for (const name of codes)
    assert.deepEqual(await proof(name, "setcode"), profile.codes[name]);
  const data = JSON.stringify(profile);
  await writeFile(destination, data, { mode: 0o600, flag: "wx" });
  console.log({
    height,
    sites: Object.keys(profile.sites).length,
    codes: codes.length,
    files: Object.values(profile.sites).reduce((n, s) => n + s.files.length, 0),
    requests,
    bytes,
    checkpoint: data.length,
    sha256: createHash("sha256").update(data).digest("hex"),
  });
} finally {
  agent.destroy();
}
