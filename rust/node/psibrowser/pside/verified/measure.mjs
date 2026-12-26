// Node 24+, standard library and the platform's exact account codec. Read-only socket.
import { request, Agent } from "node:http";
import { join } from "node:path";
import { writeFile } from "node:fs/promises";
import { setTimeout as pause } from "node:timers/promises";
import {
  accountName,
  accountNumberFromString,
} from "../../../../../packages/shared-ui/lib/account-codec.ts";

const [socketPath, host, directory] = process.argv.slice(2);
if (!directory || !socketPath.startsWith("/") || !/^[a-z0-9.-]+$/.test(host))
  throw Error("measure.mjs SOCKET DOMAIN EMPTY_OUTPUT_DIRECTORY");
const agent = new Agent({ keepAlive: true, maxSockets: 1 });
const save = (name, data) =>
  writeFile(join(directory, name), JSON.stringify(data, null, 2) + "\n", {
    mode: 0o600,
    flag: "wx",
  });
const key = (a) => {
  const b = Buffer.alloc(8);
  b.writeBigUInt64LE(accountNumberFromString(a));
  return b.toString("hex");
};
async function query(service, fields, allowError = false) {
  const start = performance.now();
  const response = await new Promise((resolve, reject) => {
    const r = request(
      {
        socketPath,
        path: "/graphql",
        agent,
        method: "POST",
        headers: {
          host: service + "." + host,
          "content-type": "application/json",
          "x-psibase-local": "1",
        },
        signal: AbortSignal.timeout(6000),
      },
      (res) => {
        const chunks = [];
        let size = 0;
        res.on("error", reject).on("data", (b) => {
          if ((size += b.length) > 2_000_000)
            res.destroy(new Error("Response too large"));
          else chunks.push(b);
        });
        res.on("end", () => resolve(Buffer.concat(chunks)));
      },
    );
    r.on("error", reject);
    r.end(JSON.stringify({ query: "{" + fields + "}" }));
  });
  const ms = performance.now() - start;
  const { data, errors } = JSON.parse(response);
  if (errors && !allowError)
    throw Error(service + ": " + errors.map((e) => e.message).join("; "));
  return { data, errors, ms, bytes: response.length };
}

const { identity, producerChanges } = (
  await query(
    "merkle",
    "identity {chain first head irreversible range bft consensusState changePending} producerChanges(from:2){start commit end startHeader commitHeader endHeader proofKind proof}",
  )
).data;
const { head } = identity;
let cursor = head + 1;
const blocks = [],
  stats = { requests: 0, bytes: 0, ms: 0 };
async function scan(service, fields) {
  const { data, bytes, ms } = await query(service, fields);
  stats.requests++;
  stats.bytes += bytes;
  stats.ms += ms;
  await pause(15);
  return data;
}
for (let i = 0; i < 48; i++) {
  const {
    merkleEventBlocks: { scanned, blocks: found },
  } = await scan(
    "explorer",
    "merkleEventBlocks(before:" +
      cursor +
      ",maxBlocks:2500){blocks{blockNum eventMerkleRoot}scanned{first last hasOlder}}",
  );
  if (scanned.last !== cursor - 1 || scanned.first >= cursor)
    throw Error("Unexpected scan range");
  blocks.push(...found);
  cursor = scanned.first;
  if (!scanned.hasOlder) break;
  if (i === 47) throw Error("Header scan stopped at the 120k block budget");
}
if (cursor !== 2)
  throw Error("No complete log, oldest available block " + cursor);
if (blocks.length > 2000)
  throw Error("Too many event blocks for a lightweight sample");
const sites = new Map(),
  codes = new Map(),
  emitters = {},
  mismatch = [];
let events = 0,
  rows = 0,
  bytesApprox = 0,
  checkpoints = 0,
  leafBytes = 0;
blocks.reverse();
for (let i = 0; i < blocks.length; i += 20) {
  const page = blocks.slice(i, i + 20);
  const data = await scan(
    "merkle",
    page
      .map(
        ({ blockNum: b }) =>
          "e" +
          b +
          ":blockEvents(block:" +
          b +
          "){event emitter key value} h" +
          b +
          ":block(number:" +
          b +
          "){count root}",
      )
      .join(" "),
  );
  for (const { blockNum: b, eventMerkleRoot: root } of page) {
    const items = data["e" + b],
      header = data["h" + b];
    if (
      header.count !== items.length ||
      header.root.toLowerCase() !== root.toLowerCase()
    )
      mismatch.push(b);
    // Logical key/value estimates, excluding framing, escaped key bytes and database overhead.
    bytesApprox += 15 + 8;
    rows++; // Block
    if (b < head) {
      bytesApprox += 15 + 36;
      rows++;
    } // RangeLeaf
    for (const item of items) {
      const { emitter, key: k, value: v } = item;
      const K = k.length / 2,
        V = v.length / 2;
      events++;
      emitters[emitter] = (emitters[emitter] ?? 0) + 1;
      leafBytes += 8 + K + V;
      bytesApprox += 19 + 32 + K + V + (27 + K + 20 + K) + (19 + 48);
      rows += 3; // Event, ByKey, Hash
      if (emitter === "merkle" && K === 4 && V === 32) {
        checkpoints++;
        bytesApprox += 15 + 40;
        rows++;
      }
      if (!["ipfs", "setcode"].includes(emitter)) continue;
      if (K !== 8 || V !== (emitter === "ipfs" ? 40 : 42) || !v.startsWith(k))
        throw Error("Unexpected deploy event at " + b);
      const account = accountName(Buffer.from(k, "hex").readBigUInt64LE());
      if (key(account) !== k.toLowerCase())
        throw Error("Unrecognized account key " + k);
      (emitter === "ipfs" ? sites : codes).set(account, {
        block: b,
        digest: v.slice(16, 80),
      });
    }
  }
}
const inventory = {
  sites: [...sites.keys()].sort(),
  codes: [...codes.keys()].sort(),
};
const history = {
  head,
  first: cursor,
  blocks: blocks.length,
  events,
  emitters,
  checkpoints,
  mismatch,
  leafBytes,
  rows,
  bytesApprox,
  scan: { ...stats, ms: Math.round(stats.ms) },
};
console.log(history, inventory);
if (!mismatch.length) await save("inventory.json", inventory);
const { chain, irreversible, range, bft, consensusState, changePending } =
  identity;
let recordsBytes = identity.first.length / 2 + 4;
const changes = producerChanges.map(
  ({
    start,
    commit,
    end,
    startHeader,
    commitHeader,
    endHeader,
    proofKind,
    proof,
  }) => {
    recordsBytes +=
      4 +
      29 +
      (startHeader.length +
        commitHeader.length +
        endHeader.length +
        proof.length) /
        2;
    return { start, commit, end, proofKind, proofBytes: proof.length / 2 };
  },
);
const {
  data: { block },
} = await query(
  "explorer",
  "block(blockNum:" +
    changes.at(-1).start +
    "){header{newConsensus{data{... on CftConsensus{cft:producers{name auth{service rawData}}} ... on BftConsensus{bft:producers{name auth{service rawData}}}}}}}",
);
const producers = Object.values(block.header.newConsensus.data)
  .flat()
  .map((p) => ({
    name: p.name,
    service: p.auth.service,
    keyBytes: p.auth.rawData.length / 2,
  }));
const descent = (await query("merkle", "descent{claim}", true)).errors?.[0]
  ?.message;
const accounts = new Set(sites.keys()),
  services = new Set();
const {
  data: { apps },
} = await query("appstore", "apps(first:48){edges{node{account}} hasNextPage}");
for (const { node } of apps.edges) accounts.add(node.account);
let after = "",
  packages = 0;
for (let i = 0; i < 10; i++) {
  const {
    data: { installed },
  } = await query(
    "packages",
    "installed(first:50" +
      (after ? ",after:" + JSON.stringify(after) : "") +
      "){edges{node{accounts services}} pageInfo{hasNextPage endCursor}}",
  );
  for (const { node } of installed.edges) {
    packages++;
    node.accounts.forEach((a) => accounts.add(a));
    node.services.forEach((s) => services.add(s));
  }
  if (!installed.pageInfo.hasNextPage) break;
  after = installed.pageInfo.endCursor;
}
function dirCID(hex) {
  const bytes = Buffer.from("01701220" + hex, "hex");
  let n = 0,
    bits = 0,
    id = "b";
  for (const x of bytes) {
    n = (n << 8) | x;
    bits += 8;
    while (bits >= 5) {
      bits -= 5;
      id += "abcdefghijklmnopqrstuvwxyz234567"[(n >>> bits) & 31];
    }
  }
  if (bits) id += "abcdefghijklmnopqrstuvwxyz234567"[(n << (5 - bits)) & 31];
  return id;
}
const current = new Set(),
  gaps = [],
  differences = [];
for (let i = 0; i < accounts.size; i += 12) {
  const page = [...accounts].slice(i, i + 12);
  const { data } = await query(
    "ipfs",
    page
      .map(
        (a, j) =>
          "a" +
          j +
          ":folder(account:" +
          JSON.stringify(a) +
          ',path:"/site",first:1){id}',
      )
      .join(" "),
  );
  page.forEach((a, j) => {
    const id = data["a" + j]?.id;
    if (id) current.add(a);
    if (id && !sites.has(a)) gaps.push(a);
    const digest = sites.get(a)?.digest;
    if (
      digest &&
      (id ?? null) !== (/^0+$/.test(digest) ? null : dirCID(digest))
    )
      differences.push(a);
  });
}
const coverage = {
  packages,
  appStore: apps.edges.length,
  partialListing: apps.hasNextPage,
  accounts: accounts.size,
  currentSites: current.size,
  sitesWithoutEvent: gaps,
  siteDiffs: differences,
  packageServices: services.size,
  servicesWithEvent: [...services].filter((a) => codes.has(a)),
};
console.log(coverage, producers);
const selected = [
  "home",
  "supervisor",
  "vault",
  "pside",
  "git",
  "github",
  "appstore",
  "tickets",
  "ai",
];
const keys = selected.map(key);
const fields =
  "found{block key value checkpoint} waiting{why} checkpointsWaiting{number why} checkpoints{number claim proof} proven{block claim proof}";
const queries = {
  home: 'proof(emitter:"ipfs",key:"' + keys[0] + '")',
  nine: selected
    .map((a, j) => a + ':proof(emitter:"ipfs",key:"' + keys[j] + '")')
    .join(" "),
  blockProofs:
    'blockProofs(relay:"ipfs",keys:' +
    JSON.stringify(keys) +
    ",changesKnown:0,blocksHeld:[]){" +
    fields +
    "}",
  proofs:
    'proofs(relay:"ipfs",keys:' +
    JSON.stringify(keys) +
    ",changesKnown:0,checkpointsHeld:[]){" +
    fields +
    "}",
};
const timings = {};
for (const [kind, fields] of Object.entries(queries)) {
  const samples = [];
  let response;
  for (let r = 0; r < 11; r++) {
    response = await query("merkle", fields);
    if (r > 0) samples.push(response.ms);
    await pause(15);
  }
  samples.sort((a, b) => a - b);
  const item = response.data[kind],
    info = {
      bytes: response.bytes,
      medianMs: +((samples[4] + samples[5]) / 2).toFixed(3),
      maximumMs: +samples.at(-1).toFixed(3),
    };
  if (item)
    Object.assign(info, {
      found: item.found.length,
      finality: item.checkpoints.length,
      missing: item.checkpointsWaiting.length,
      reason: item.checkpointsWaiting[0]?.why,
    });
  else
    Object.assign(info, {
      receiptBytes: Object.values(response.data).reduce(
        (s, t) => s + Buffer.byteLength(t),
        0,
      ),
    });
  timings[kind] = info;
}
const report = {
  chain,
  irreversible,
  range,
  bft,
  consensusState,
  changePending,
  producers,
  changes,
  descent,
  recordsBytes,
  history,
  coverage,
  selected,
  timings,
};
console.log(timings);
await save("metrics.json", report);
agent.destroy();
