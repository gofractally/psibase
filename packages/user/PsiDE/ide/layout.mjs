// The source tree is the user's snapshot. Only these files become static
// release inputs. Leave legacy layouts alone and reject ambiguous overlays.
const destinations = new Map([
  ["psibase.json", "psibase.json"],
  ["appstore/profile.json", "profile.json"],
  ["appstore/terms.md", "terms-of-service.md"],
  ["appstore/listing.md", "appstore/listing.md"],
  ["appstore/icon.svg", "appstore/img/icon.svg"],
  ["appstore/banner.svg", "appstore/img/banner.svg"],
  ["ui/_csp", "site/_csp"],
  ["ui/_spa", "site/_spa"],
  ["ui/_csp-paths", "site/_csp-paths"],
]);
export function releasePath(path) {
  if (/^appstore\/screenshots\/[\w.-]+\.(?:jpe?g|png|webp)$/i.test(path))
    return "appstore/img/" + path.split("/").pop();
  return destinations.get(path);
}

export function sourceLayout(files) {
  if (!files.has("psibase.json")) return files;
  if (!files.has("ui/index.html") || files.has("index.html"))
    throw Error("Use ui/index.html for an application project.");
  const inputs = new Map();
  for (const [name, data] of files) {
    if (name.startsWith("release/"))
      throw Error(
        "Remove the old release/ tree before using the application layout.",
      );
    const output = releasePath(name);
    if (!output && name.startsWith("appstore/"))
      throw Error("Unrecognized App Store file " + name);
    const path = output
      ? "release/" + output
      : name === "ui/index.html"
        ? "index.html"
        : name;
    if (inputs.has(path)) throw Error("Duplicate input for " + path);
    inputs.set(path, data);
  }
  return inputs;
}

export function checkComponents(files, manifest, account) {
  if (manifest.components === undefined) return;
  if (
    !Array.isArray(manifest.components) ||
    manifest.components.length === 0 ||
    manifest.components.length > 64
  )
    throw Error("Invalid application components.");
  const seen = new Set();
  for (const part of manifest.components) {
    if (
      !part ||
      ![
        "service",
        "query",
        "verify",
        "plugin",
        "api",
        "types",
        "cli",
        "ui",
        "module",
      ].includes(part.role) ||
      !["cpp", "rust", "tsx"].includes(part.language) ||
      !files.has(part.source) ||
      seen.has(part.source) ||
      !part.source.endsWith(
        "." + (part.language === "rust" ? "rs" : part.language),
      ) ||
      !/^[a-z][a-z0-9-]*(?:\+[0-9]+)?$/.test(part.account) ||
      !Array.isArray(part.dependencies) ||
      part.dependencies.some((s) => typeof s !== "string" || !s)
    )
      throw Error("Invalid application component " + part?.source);
    if (
      part.role === "module" &&
      (part.source !== manifest[part.language] || part.account !== account)
    )
      throw Error("The declared module does not match the app build.");
    seen.add(part.source);
  }
  if (
    !manifest.components.some(
      (p) =>
        p.role === "ui" && p.source === manifest.entry && p.account === account,
    )
  )
    throw Error("The UI component must identify this app's entry point.");
}
