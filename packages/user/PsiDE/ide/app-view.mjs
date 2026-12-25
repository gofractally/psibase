// Keep presentation derived from the current snapshot. Every editable row
// points back to one real file, even during an invalid manifest edit.
import { linkedAccounts } from "./account-api.mjs";
import { releasePath } from "./layout.mjs";
import { extractSchemas } from "./schema.mjs";
const decoder = new TextDecoder();

export function projectInfo(files) {
  let manifest;
  try {
    manifest = JSON.parse(decoder.decode(files.get("pside.json")));
  } catch {}
  const parts = Array.isArray(manifest?.components)
    ? manifest.components.filter(
        (part) =>
          files.has(part?.source) &&
          typeof part.account === "string" &&
          typeof part.role === "string",
      )
    : [];
  const variants = parts.filter((part) => part.role === "service");
  const service = variants.find(
    (part) => part.language === manifest.implementation,
  );
  const switchable =
    variants.length === 2 &&
    !!service &&
    ["rust", "cpp"].every((language) =>
      variants.some(
        (part) =>
          part.account === service.account && part.language === language,
      ),
    );
  return {
    parts,
    service,
    switchable,
    entry:
      service?.source ?? manifest?.rust ?? manifest?.cpp ?? manifest?.entry,
  };
}

// The selected service is part of the source snapshot. Leave the rest of
// pside.json byte-identical, including its indentation and trailing newline.
export function selectImplementation(files, language) {
  const { parts, switchable } = projectInfo(files);
  const part = parts.find(
    (p) => p.role === "service" && p.language === language,
  );
  if (!switchable || !part) throw Error("Missing service implementation.");
  const raw = new TextDecoder("utf-8", { fatal: true }).decode(
    files.get("pside.json"),
  );
  const pattern = /("implementation"\s*:\s*)"(?:rust|cpp)"/g;
  const next = raw.replace(pattern, '$1"' + language + '"');
  if (
    raw.match(pattern)?.length !== 1 ||
    JSON.parse(next).implementation !== language
  )
    throw Error("Set the service implementation in pside.json.");
  files.set("pside.json", new TextEncoder().encode(next));
  return part.source;
}

const roles = new Map([
  ["service", ["Services", "Service"]],
  ["query", ["Services", "Query service"]],
  ["verify", ["Services", "Verifier"]],
  ["module", ["Services", "Wasm module"]],
  ["types", ["Services", "Shared types"]],
  ["plugin", ["Client", "Client plugin"]],
  ["api", ["Client", "Client API"]],
  ["cli", ["Client", "CLI view"]],
  ["ui", ["User Interface", "Entry point"]],
]);

function category(path) {
  if (path.startsWith("libraries/")) return "Libraries";
  if (path.startsWith("deps/")) return "Pinned Interfaces";
  if (path.startsWith("docs/api/")) return "API Documentation";
  if (/(^|\/)tests?\/|\/tests\.rs$|\.test\./.test(path)) return "Tests";
  if (/(^|\/)(?:Cargo\.toml|package\.json|[^/]+\.lock)$/.test(path))
    return "Build Configuration";
  if (
    /^(?:services?|query-service|verify|core)\//.test(path) ||
    /^src\/[^/]+\.(rs|cpp|hpp)$/.test(path)
  )
    return "Services";
  if (
    /^(?:client(?:-plugin)?|cli(?:-view)?|shared|schema)\/|\.graphql$/.test(
      path,
    )
  )
    return "Client";
  if (/^(?:src\/|ui\/|index\.html$|release\/site\/)/.test(path))
    return "User Interface";
  if (
    /^(?:release\/)?(?:appstore\/|profile\.json$|terms-of-service\.md$)/.test(
      path,
    )
  )
    return "App Store";
  if (/\.json$|\.toml$|_package\.rs$/.test(path)) return "Build Configuration";
  return "Project";
}

function sourceName(path, part, role) {
  if (path.startsWith("deps/")) return path.slice(5);
  if (path.startsWith("libraries/")) return path.slice(10);
  const leaf = path.split("/").pop();
  if (part && role) {
    if (["service", "module", "query", "verify"].includes(part.role))
      return "@" + part.account;
    if (part.role !== "ui") return role;
  }
  if (leaf === "Cargo.toml" && leaf !== path)
    return path.slice(0, path.lastIndexOf("/"));
  if (path === "src/lib.rs") return "Shared types";
  if (leaf === "lib.rs") return path.replace(/\/src\/lib\.rs$/, "");
  return leaf;
}

export function applicationGroups(
  files,
  outputs,
  info = projectInfo(files),
  index,
) {
  const groups = new Map(
    [
      "Services",
      "Client",
      "User Interface",
      "Tests",
      "App Store",
      "Generated",
      "Dependencies",
      "Pinned Interfaces",
      "Libraries",
      "API Documentation",
      "Build Configuration",
      "Project",
    ].map((name) => [name, []]),
  );
  const parts = new Map(info.parts.map((p) => [p.source, p]));
  groups.set("Dependencies", linkedAccounts(files, info.parts, index));
  // Exclude source snapshots and byte-for-byte package inputs. Generated rows
  // address the release map only, never the working tree.
  const copies = new Set();
  for (const path of [...files.keys()].sort()) {
    const release =
      releasePath(path) ?? (path.startsWith("release/") ? path.slice(8) : null);
    if (release) copies.add(release);
    const part = parts.get(path);
    const [group, role] = roles.get(part?.role) ?? [category(path)];
    groups.get(group).push({
      path,
      name: sourceName(path, part, role),
      role,
      target: !!part && part === info.service,
    });
  }
  for (const path of [...(outputs?.keys() ?? [])].sort()) {
    if (!copies.has(path) && !path.startsWith("source/"))
      groups.get("Generated").push({
        path,
        name: path
          .replace(/^client-plugin\/api\//, "api/")
          .replace(/^(?:server|site|schema|client|cli)\//, ""),
        generated: true,
      });
  }
  // Keep the manifest's component order (including both service languages)
  // above their companion files, and binaries above the generated schemas.
  const rank = (row) =>
    row.path?.endsWith(".wasm")
      ? -1
      : row.role
        ? info.parts.indexOf(parts.get(row.path))
        : info.parts.length;
  for (const rows of groups.values()) rows.sort((a, b) => rank(a) - rank(b));
  return [...groups].filter(
    ([group, rows]) =>
      group === "Generated" || group === "Dependencies" || rows.length,
  );
}

// Binary outputs stay inert. Read only the bytes of the embedded section.
export async function binaryDetails(path, bytes) {
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  const hash = Array.from(new Uint8Array(digest), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("");
  let details = "\n\nSHA-256\n" + hash;
  if (path.endsWith(".wasm")) {
    let records;
    try {
      records = extractSchemas(bytes);
    } catch {
      return details + "\n\nNo readable psibase.schemas section.";
    }
    details += "\n\nEmbedded schemas";
    for (const [name, data] of records)
      details += "\n" + name + " · " + data.length + " bytes";
  }
  return details;
}
