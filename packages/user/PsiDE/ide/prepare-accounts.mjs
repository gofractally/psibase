// Maintainer tool. Read the configured chain package mirror and publish only
// its service metadata and GraphQL declarations. Never instantiate package code.
import { createHash } from "node:crypto";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import "./sdk/jszip.js";
import { attachDocs } from "./doc-reference.mjs";
import { serviceAPI } from "./service-api.mjs";

const mirror = process.env.PSIBASE_PACKAGE_DIR;
if (!mirror)
  throw Error("Set PSIBASE_PACKAGE_DIR to the chain package mirror.");
const index = JSON.parse(await readFile(join(mirror, "index.json"), "utf8"));
const compare = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const byName = (a, b) => compare(a.name, b.name);
const root = (account) => account.split("+")[0];
const sorted = (map) =>
  Object.fromEntries([...map].sort(([a], [b]) => compare(a, b)));
const names = new Map(),
  aliases = new Map(),
  owners = new Map();
const packages = index
  .filter((p) => p.name !== "ReservedNames" && p.accounts?.length)
  .sort(byName);

// Prefer a published service over an app that simply depends on it (for
// example AccountsService provides the accounts ABI to the Accounts app).
for (const pkg of packages) {
  const exports = pkg.exports || [];
  const primary = root(
    exports[0]?.service || pkg.services?.[0] || pkg.accounts[0],
  );
  names.set(pkg.name, primary);
  const kebab = pkg.name.replace(/([a-z0-9])([A-Z])/g, "$1-$2").toLowerCase();
  aliases.set(pkg.name.toLowerCase(), primary);
  aliases.set(kebab, primary);
  for (const { name, service } of exports)
    aliases.set(name.toLowerCase(), service);
  for (const account of pkg.accounts) {
    if (!/^[a-z0-9-]+(?:\+\d+)?$/.test(account))
      throw Error("Invalid account in " + pkg.name);
    const rank = pkg.services?.includes(account)
      ? 3
      : exports.some((x) => x.service === account)
        ? 2
        : 1;
    if (rank > (owners.get(account)?.rank || 0))
      owners.set(account, { pkg, rank });
  }
}

// The mirror identifies what is installed. Read the matching checkout for
// prose that is not included in its wire schemas. Never use an archive path
// to choose a source file. Origins in the SDK are repository-relative.
const checkout =
  process.argv[2] || process.env.PSIBASE_SOURCE || join(mirror, "../../../..");
const sources = new Map();
async function source(file) {
  if (!sources.has(file)) {
    sources.set(
      file,
      readFile(join(checkout, file), "utf8").catch((e) => {
        if (e.code === "ENOENT") return "";
        throw e;
      }),
    );
  }
  return sources.get(file);
}

function plain(doc) {
  return doc
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/\[\x60([^\x60]+)\x60\]/g, "$1")
    .replace(/\*\*|\x60/g, "")
    .replace(/\s+/g, " ")
    .trim();
}
function summary(body) {
  const first = plain(
    body.split(/\n\s*\n/)[0].replace(/^\*\*Brief\.\*\*\s*/, ""),
  );
  if (first.length <= 215) return first;
  const sentence = first.match(/^.{28,212}?[.?!](?= |$)/);
  return sentence?.[0] || first.slice(0, 210).replace(/\s+\S*$/, "") + "…";
}
function document(row, origin, body, description) {
  if (!body || !row) return;
  row.origin = origin;
  row.description = description || summary(body);
  row.documentation = body.trim();
}

const handbookPath = "packages/user/Tokens/docs/tokens.md";
const handbook = await source(handbookPath);
if (!handbook && packages.some((p) => p.name === "Tokens"))
  throw Error(
    "Pass the matching Psibase source checkout to prepare-accounts.mjs.",
  );
const tokenDocs = new Map();
const headings = [...handbook.matchAll(/^(#{1,5}) (.+)$/gm)];
let chapter;
for (const [i, m] of headings.entries()) {
  const [, level, heading] = m;
  if (level.length <= 3) {
    chapter = heading.split(" ")[0];
    continue;
  }
  const group = { 4.1: "actions", 4.6: "types", 5.1: "tables", 4.3: "queries" }[
    chapter
  ];
  if (!group || (group === "queries" ? level.length !== 5 : level.length !== 4))
    continue;
  const section =
    group === "queries" && heading.includes("(query type)")
      ? "queryTypes"
      : group;
  if (group === "queries" && !/\(query(?: type)?\)$/.test(heading)) continue;
  const names = heading.replace(/ \(.*$/, "").split(/,\s*/);
  const anchor = heading
    .toLowerCase()
    .replace(/[^a-z0-9 -]/g, "")
    .replaceAll(" ", "-");
  const body = handbook
    .slice(m.index + m[0].length, headings[i + 1]?.index)
    .trim()
    .replace(/^\x60[^\x60]*\x60\n\s*\n/, "")
    .trim();
  for (const name of names)
    tokenDocs.set(section + "." + name, {
      origin: handbookPath + "#" + anchor,
      body,
    });
}

// UI hints supplement the schema's numeric wire types. Only attach them to
// matching signatures, with the policy values read from tokens_core::State.
const stateSource = await source("packages/user/Tokens/core/src/lib.rs");
const states = stateSource.match(/pub enum State\s*\{([^}]*)\}/)?.[1] || "";
const policies = {
  Ask: "Wait for the recipient to accept each deposit. This is the default.",
  Accept:
    "Credit the recipient immediately unless the sender sets the wait flag.",
  Reject: "Refuse the deposit, even if it would otherwise wait for acceptance.",
};
const values = [...states.matchAll(/^\s*(\w+)\s*=\s*(\d+),/gm)].map(
  ([, name, value]) => ({ value, name, description: policies[name] }),
);
function tokenParameters(row) {
  if (row.signature === "setState(token_id: u32, state: u8)") {
    if (
      values.length !== 3 ||
      values.some(
        ({ name, value }) =>
          !tokenDocs
            .get("actions.setState")
            .body.includes("| " + value + " | " + name.toLowerCase() + " |"),
      )
    )
      throw Error(
        "Check the Tokens deposit policy against the matching handbook.",
      );
    row.description =
      "Choose how deposits from other accounts reach your balance for this token. Existing holdings and pending transfers stay unchanged.";
    row.params = [
      {
        name: "token_id",
        type: "u32",
        description: "ID of a live token the sender has already accepted.",
      },
      {
        name: "state",
        type: "u8",
        label: "DepositPolicy",
        description:
          "How to handle future deposits from other accounts into the sender’s own balance.",
        values,
      },
    ];
    row.auth =
      "The sender must have accepted the token. This changes only the sender’s own balance policy.";
    row.emits =
      "StateSet(account, token, state) goes only to the sender when the policy changes.";
    row.example = "setState(1, 1)";
  }
  if (row.signature === "setHalves(token_id: u32, a: u32, b: u32)") {
    row.params = [
      {
        name: "token_id",
        type: "u32",
        description:
          "ID of the live token whose wallet display the issuer wants to change.",
      },
      {
        name: "a",
        type: "u32",
        description:
          "First underlying token ID. Its record must exist and its ID must differ from token_id.",
      },
      {
        name: "b",
        type: "u32",
        description:
          "Second underlying token ID. Its record must exist and its ID must differ from both token_id and a. Set a and b to zero together to clear the pair.",
      },
    ];
    row.auth =
      "Only the issuer of token_id may change its pair while the token is live.";
    row.emits =
      "HalvesSet(token, a, b) is public when the pair changes. Both IDs are zero when cleared.";
    row.example = "setHalves(42, 1, 2)";
  }
}

function addTokenDocs(api) {
  const records = new Map(
    api.tables.map((t) => [t.signature.slice(t.name.length + 2), t.name]),
  );
  for (const group of ["actions", "types", "tables", "queries", "queryTypes"]) {
    for (const row of api[group]) {
      const ref =
        tokenDocs.get(group + "." + row.name) ||
        (group === "types" && tokenDocs.get("tables." + records.get(row.name)));
      if (!ref) continue;
      const brief =
        group === "actions" && row.name === "setHalves"
          ? "The issuer sets the two tokens a pool share represents for wallet display. Pass zero for both to clear them. Tokens does not verify backing or redemption."
          : undefined;
      document(row, ref.origin, ref.body, brief);
      if (group === "actions") tokenParameters(row);
    }
  }
}

// These NFT entry points have no doc comments. Summaries follow their
// definitions in Nft/service/src/lib.rs and link to each declaration.
const nftBrief = {
  ownerChange:
    "Reports minting, burning, an offer, an accepted offer or a withdrawal. The NFT ID and both accounts are indexed for history lookups.",
  init: "Initializes NFT storage and the ownerChange history indexes once.",
  mint: "Mints an NFT with the sender as issuer and owner. Omit nftId to allocate the next free ID, or choose a nonzero ID that has never been used.",
  burn: "The owner permanently destroys the NFT. Withdraw an outstanding offer first. A burned ID cannot be minted again.",
  credit:
    "The owner offers an NFT to the named recipient. Ownership stays with the sender until the recipient calls debit.",
  transfer:
    "Offers the NFT and immediately completes the transfer if the recipient has auto-debit enabled. Otherwise the recipient must call debit.",
  uncredit:
    "The owner withdraws a pending offer before the recipient accepts it.",
  debit:
    "The recipient accepts a pending offer and takes ownership. The sender must be the account named as debitor.",
  getNft:
    "Returns the NFT ID, issuer and current owner, or no record if the NFT does not exist.",
  exists: "Reports whether an active NFT exists for the supplied ID.",
  Nft: "An NFT’s unique ID, original issuer and current owner.",
  CreditRecord:
    "An outstanding offer from the current owner (creditor) to the intended recipient (debitor).",
  NftHolder:
    "The account’s preference for accepting NFT transfers automatically.",
  UserPending: "An index connecting an account to a pending NFT offer.",
  Burned: "A retired NFT ID. Minting cannot reuse it.",
  ConfigRow:
    "The allocation cursor used when minting without an explicit NFT ID.",
};

// Collect documentation attached to declarations, skipping intervening Rust
// attributes. Never add a member unless it also exists in the installed ABI.
function rustDeclarations(text) {
  const entries = [];
  const lines = text.split(/\r?\n/);
  let docs = [],
    attrs = "",
    inAttribute = false,
    start;
  for (const [index, line] of lines.entries()) {
    const trimmed = line.trim();
    if (trimmed.startsWith("///")) {
      if (!docs.length) start = index + 1;
      docs.push(trimmed.slice(3).replace(/^ /, ""));
      continue;
    }
    if (inAttribute || trimmed.startsWith("#[")) {
      attrs += trimmed;
      inAttribute = !trimmed.endsWith("]");
      continue;
    }
    if (/^\/\//.test(trimmed)) continue;
    const event = attrs.includes("#[bit(") && trimmed.match(/^(\w+)\s*[({,]/);
    if (event && docs.length) {
      entries.push({
        name: event[1],
        group: "events",
        line: start,
        body: docs.join("\n").trim(),
      });
    }
    const match = trimmed.match(
      /^(?:pub(?:\([^)]*\))?\s+)?(fn|enum|struct|type)\s+(\w+)/,
    );
    if (match && (match[1] !== "fn" || /#\[(?:action|event)\b/.test(attrs))) {
      const [, kind, name] = match;
      entries.push({
        name,
        group:
          kind === "fn"
            ? attrs.includes("#[event")
              ? "events"
              : "actions"
            : "types",
        line: docs.length ? start : index + 1,
        body: docs.join("\n").trim(),
      });
    }
    docs = [];
    attrs = "";
  }
  return entries;
}

// Some SDK methods (notably Accounts) carry their public comments only
// in the C++ declarations. Index comments followed by a declaration.
function headerDeclarations(text) {
  const entries = [];
  let docs = [],
    line;
  for (const [i, source] of text.split(/\r?\n/).entries()) {
    const trimmed = source.trim();
    if (trimmed.startsWith("///")) {
      if (!docs.length) line = i + 1;
      docs.push(trimmed.slice(3).replace(/^ /, ""));
      continue;
    }
    if (!docs.length) continue;
    const type = trimmed.match(/^(?:struct|class|enum(?: class)?)\s+(\w+)/);
    const method = trimmed.match(/\b(\w+)\s*\(/);
    if (type || method)
      entries.push({
        name: (type || method)[1],
        group: type ? "types" : "actions",
        line,
        body: docs.join("\n").trim(),
      });
    docs = [];
  }
  return entries;
}

const shared = new Map();
for (const name of [
  "account_number",
  "memo",
  "history_event",
  "method_number",
  "block",
  "http",
]) {
  const file = "rust/psibase/src/" + name + ".rs";
  for (const d of rustDeclarations(await source(file))) {
    if (d.group === "types" && d.body)
      shared.set(d.name, { origin: file + "#L" + d.line, body: d.body });
  }
}

async function addSourceDocs(api, pkg) {
  const { account } = api;
  for (const row of api.types) {
    const ref = shared.get(row.name);
    if (ref) document(row, ref.origin, ref.body);
  }
  if (account !== api.root) return;
  const moduleName = account.replaceAll("-", "_");
  const packageName = pkg.replace(/Service$/, "");
  const sdkName = packageName.replace(/([a-z])([A-Z])/g, "$1_$2").toLowerCase();
  const files = new Set([
    "rust/psibase/src/services/" + moduleName + ".rs",
    "rust/psibase/src/services/" + sdkName + ".rs",
    "packages/user/" + packageName + "/service/src/lib.rs",
    "packages/system/" + packageName + "/service/src/lib.rs",
    "packages/system/" + packageName + "/service-rs/src/lib.rs",
    "packages/user/" + packageName + "/services/" + moduleName + ".rs",
    "packages/user/" + packageName + "/shared/" + moduleName + "_types.rs",
    "packages/system/" +
      packageName +
      "/include/services/system/" +
      packageName +
      ".hpp",
    "packages/user/" +
      packageName +
      "/include/services/user/" +
      packageName +
      ".hpp",
  ]);
  for (const file of files) {
    const text = await source(file);
    if (!text) continue;
    const localNft =
      account === "nft" && file === "packages/user/Nft/service/src/lib.rs";
    const declarations = file.endsWith(".hpp")
      ? headerDeclarations(text)
      : rustDeclarations(text);
    for (const decl of declarations) {
      const item =
        api[decl.group].find((r) => r.name === decl.name) ||
        (decl.group === "types" &&
          api.queryTypes.find((r) => r.name === decl.name));
      if (
        decl.name === packageName &&
        file.endsWith(".hpp") &&
        api.actions.length === 1 &&
        !api.actions[0].documentation
      ) {
        document(api.actions[0], file + "#L" + decl.line, decl.body);
      }
      if (!item || item.documentation) continue;
      const body =
        decl.body ||
        (localNft && Object.hasOwn(nftBrief, decl.name)
          ? nftBrief[decl.name]
          : "");
      document(item, file + "#L" + decl.line, body);
      if (decl.group === "events" && item.kind === "UI" && body) {
        const variant = api.types.find((r) => r.name.endsWith("." + item.name));
        document(variant, item.origin, body);
      }
    }
  }
  for (const table of api.tables) {
    const row = api.types.find(
      (t) => table.signature === table.name + ": " + t.name,
    );
    if (row?.documentation)
      document(
        table,
        row.origin,
        row.documentation + "\n\n" + table.description,
        row.description,
      );
  }
}

const accounts = new Map();
for (const pkg of packages) {
  if (
    !/^[a-zA-Z0-9_-]+\.psi$/.test(pkg.file) ||
    !/^[a-zA-Z0-9_-]+$/.test(pkg.name)
  )
    throw Error("Invalid package file for " + pkg.name);
  const bytes = await readFile(join(mirror, pkg.file));
  const sha256 = createHash("sha256").update(bytes).digest("hex");
  if (sha256 !== pkg.sha256.toLowerCase())
    throw Error("Package hash mismatch for " + pkg.name);
  const zip = await globalThis.JSZip.loadAsync(bytes);
  const read = async (name) => zip.file(name)?.async("string");
  const json = async (name) => {
    const source = await read(name);
    return source && JSON.parse(source);
  };
  for (const account of pkg.accounts) {
    if (owners.get(account).pkg !== pkg) continue;
    const stem = "service/" + account.replace("+", "/");
    const schema = (await json(stem + ".json"))?.schema;
    const ui = await json(stem + ".ui-events.json");
    const sdl = (await read(stem + ".query.graphql")) || "";
    // The published account can reuse code declared under another name,
    // such as the nop implementation installed as events+3. Route using the
    // authenticated archive entry and preserve the declared name separately.
    const dependencies = (pkg.depends || [])
      .map((dep) => names.get(dep.name))
      .filter((dep) => dep && dep !== root(account));
    accounts.set(account, {
      account,
      root: root(account),
      declaredService:
        schema && schema.service !== account ? schema.service : undefined,
      package: pkg.name,
      version: pkg.version,
      sha256,
      description: pkg.description || "",
      dependencies: [...new Set(dependencies)].sort(),
      ...serviceAPI(schema, ui, sdl),
    });
    const api = accounts.get(account);
    for (const row of [...api.queries, ...api.queryTypes]) {
      row.origin = pkg.file + "!/" + stem + ".query.graphql#" + row.name;
      if (row.description)
        document(
          row,
          row.origin,
          [row.description, row.documentation].filter(Boolean).join("\n\n"),
        );
    }
    await addSourceDocs(api, pkg.name);
    if (api.root === "tokens") {
      for (const file of [
        "rust/psibase/src/services/tokens.rs",
        "rust/psibase/src/services/token_types/content_id.rs",
      ]) {
        for (const decl of rustDeclarations(await source(file))) {
          if (decl.group !== "types" || !decl.body) continue;
          const row = api.queryTypes.find((t) => t.name === decl.name);
          if (row && !row.documentation)
            document(row, file + "#L" + decl.line, decl.body);
        }
      }
      addTokenDocs(api);
    }
    // Publisher sidecars travel beside their authenticated schema in the
    // package mirror. Require byte-for-byte binding before indexing them.
    const docs = zip.file(stem + ".docs.json");
    if (docs) {
      const schemaFile = zip.file(stem + ".json");
      if (!schemaFile) throw Error("Documentation without schema " + stem);
      await attachDocs(api, await docs.async("uint8array"), await schemaFile.async("uint8array"));
    }
  }
}

// The public account routes queries to an auxiliary service. Also expose
// the original endpoint's own entry so exact +N imports resolve independently.
for (const api of accounts.values()) {
  const parent = accounts.get(api.root);
  if (api !== parent && parent && api.sdl) {
    parent.queries.push(...api.queries);
    parent.queries.sort(byName);
    const existing = new Set(
      [...parent.types, ...parent.queryTypes].map((row) => row.name),
    );
    parent.queryTypes.push(
      ...api.queryTypes.filter((row) => !existing.has(row.name)),
    );
    parent.queryTypes.sort(byName);
    parent.sdl = [parent.sdl, api.sdl].filter(Boolean).join("\n\n");
  }
}
for (const [key, value] of aliases)
  if (!accounts.has(value)) aliases.delete(key);
const output =
  JSON.stringify({
    version: 1,
    accounts: sorted(accounts),
    aliases: sorted(aliases),
  }) + "\n";
await writeFile(new URL("./sdk/accounts.json", import.meta.url), output);
console.log(
  "Published",
  accounts.size,
  "accounts and",
  aliases.size,
  "aliases in",
  Buffer.byteLength(output),
  "bytes",
);
