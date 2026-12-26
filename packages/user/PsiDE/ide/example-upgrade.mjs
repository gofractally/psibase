import { localInput } from "./project.mjs";
import { safePath } from "./files.mjs";

const base = "examples/tickets/";
const digest = async (bytes) =>
  Array.from(
    new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)),
    (value) => value.toString(16).padStart(2, "0"),
  ).join("");
const decode = (bytes) =>
  new TextDecoder("utf-8", { fatal: true }).decode(bytes);

// Only adapt imports when moving edited sources. Carry other edits byte for
// byte. Leave an edited table declaration inline so no user code is lost.
function moved(path, bytes) {
  if (!/\.(?:tsx?|rs|html)$/.test(path)) return bytes;
  const before = decode(bytes);
  let next = before;
  if (path.endsWith(".tsx") || path.endsWith(".ts")) {
    const names = {
      app: "Tickets",
      events: "Events",
      wallet: "Wallet",
      organize: "Organize",
      scan: "Scan",
    };
    next = next.replace(
      /(["'])\.\/(app|events|wallet|organize|scan)\1/g,
      (_, q, name) => q + "./" + names[name] + q,
    );
  } else if (path === "index.html")
    next = next.replace("/src/main.tsx", "/ui/main.tsx");
  else if (path === "client-plugin/src/lib.rs")
    next = next.replace(
      /^((?:pub )?mod (node|pass|picture);)/gm,
      '#[path = "tickets_$2.rs"]\n$1',
    );
  else if (path === "core/src/lib.rs")
    next = next.replace(
      "pub mod query;",
      '#[path = "tickets_read.rs"]\npub mod query;',
    );
  else if (path === "client-plugin/api/src/lib.rs")
    next = next
      .replace("../schema.bin", "../client-plugin/api/schema.bin")
      .replace("pub mod live;", '#[path = "tickets_live.rs"]\npub mod live;');
  else if (path === "service/src/lib.rs")
    next = next.replace(
      "mod tests;",
      '#[path = "../tests/tickets.rs"]\nmod tests;',
    );
  return next === before ? bytes : new TextEncoder().encode(next);
}

// Only the built-in example can migrate. Stock manifests and the lock must
// be recognizable. A conflicting path or a failed read leaves it untouched.
export async function upgradeExample(item, files, read = localInput) {
  if (
    item?.folder === "tickets" &&
    files.has("pside.lock") &&
    (await digest(files.get("pside.lock"))) ===
      "cf604ee193d5366d22438aeceb8fe2f42e306700b8edb94e3ee32d0e0d46a9f2"
  ) {
    // Replace the old C++ implementation and its two adapters as a unit.
    // Imported projects, conflicting pins and local service edits stay intact.
    const prior = {
      "services/tickets.cpp":
        "0456877a55735f69e7824930bf60ce34a903b574ea1087158ff0ec566bbd5f65",
      "services/tickets.hpp":
        "e608246a22e2466524bb60584a06f8e5f516c1bc057b2a8d8c1b5c5cf4d74972",
      "services/tickets_bridge.rs":
        "2747f33ba1acd982f24c9a31bb390896cd023c93cb4106f7457db76da0390e90",
      "services/tickets_host.rs":
        "fbf5d63a6ab125ad3fdb14541a88e2d828c32b333ab1a705825c67544d0193d5",
    };
    for (const [path, hash] of Object.entries(prior))
      if (!files.has(path) || (await digest(files.get(path))) !== hash)
        return 0;
    const fresh = item.files.filter(
      (p) => p.startsWith("deps/") || p === "dependencies.lock",
    );
    if (!fresh.length || fresh.some((p) => files.has(p))) return 0;
    const staged = new Map();
    for (const p of [
      ...fresh,
      "services/tickets.cpp",
      "services/tickets.hpp",
      "pside.lock",
    ])
      staged.set(p, await read(base + safePath(p)));
    if (
      files.has("README.md") &&
      (await digest(files.get("README.md"))) ===
        "9496e6992d8abb2b29b26c478740ba860f4c0349d761e3f67d17e8228da6fd4f"
    )
      staged.set("README.md", await read(base + "README.md"));
    for (const path of Object.keys(prior)) files.delete(path);
    for (const [path, data] of staged) files.set(path, data);
    return staged.size;
  }
  // Refresh only the stock lock of an existing built-in Tickets workspace.
  // Never silently repin an imported project or overwrite local edits.
  if (
    item?.folder === "tickets" &&
    files.has("psibase.json") &&
    files.has("pside.lock") &&
    [
      "889c7a1dbd5fa06dcf53efc3c60a81a7dc92fe45cf7ef9e0f1f80adf80f2d4e6",
      "b84f5e20ad3e95f06b4cc2cc51e89d31c6ae823028298fe4df2d0a535b0b5126",
    ].includes(await digest(files.get("pside.lock")))
  ) {
    files.set("pside.lock", await read(base + "pside.lock"));
    return 1;
  }
  if (
    item?.folder === "tickets" &&
    files.has("psibase.json") &&
    files.has("pside.lock") &&
    (await digest(files.get("pside.lock"))) ===
      "7cd52d8d1692a2f484a8a77478c11b40131281b284136b936a6e323bfe2121b5"
  ) {
    const staged = new Map([["pside.lock", await read(base + "pside.lock")]]);
    for (const [key, hash] of [
      [
        "services/tickets.rs",
        "49b777b013efddabc18f718a8dc2f1306eb7c1ec472497500cd6acb85c00d320",
      ],
      [
        "services/tickets.cpp",
        "a51316a8ac7d31c92f6b22d5b702780c2972b1935937e29135c067ca189a5104",
      ],
    ])
      if (files.has(key) && (await digest(files.get(key))) === hash)
        staged.set(key, await read(base + key));
    for (const [path, data] of staged) files.set(path, data);
    return staged.size;
  }
  if (
    item?.folder !== "tickets" ||
    !files.has("pside.json") ||
    !files.has("release/psibase.json") ||
    !item.files.includes("pside.lock")
  )
    return 0;
  const json = async (path) => JSON.parse(decode(await read(path)));
  const previous = await json("sdk/tickets-v1.json");
  const id = await digest(files.get("pside.json"));
  const legacy =
    id === previous["pside.json"].sha256
      ? null
      : await json("sdk/legacy-tickets.json");
  if (legacy && id !== legacy["pside.json"]) return 0;
  const stock = new Set(item.files),
    edits = new Map();
  for (const [path, data] of files) {
    const file = previous[path];
    if (legacy && Object.hasOwn(legacy, path) && path !== "README.md") {
      if ((await digest(data)) !== legacy[path]) return 0;
      continue;
    }
    if (!file) {
      if (stock.has(path) || path.startsWith("release/")) return 0;
      edits.set(path, data);
      continue;
    }
    if ((await digest(data)) === file.sha256) continue;
    if (path === "pside.lock" || path.endsWith("Cargo.toml")) return 0;
    edits.set(file.path, moved(path, data));
  }
  const staged = new Map();
  await Promise.all(
    item.files.map(async (path) => {
      staged.set(path, edits.get(path) ?? (await read(base + safePath(path))));
    }),
  );
  for (const [path, data] of edits) staged.set(path, data);
  files.clear();
  for (const path of [...staged.keys()].sort())
    files.set(path, staged.get(path));
  return files.size;
}

export async function ticketsBuildNote(files) {
  const m = JSON.parse(decode(files.get("pside.json")));
  if (m.cargo === "tickets-v2")
    return (
      "Home  Testing three locally built services and the rebuilt Tickets client · " +
      (m.implementation === "cpp" ? "C++" : "Rust") +
      " ledger."
    );
  return "Legacy project · export your edits before restoring the current source example.";
}
