// The browser, CLI and optional signing bridge enforce the same path rules.
export function safePath(name) {
  if (
    typeof name !== "string" ||
    !name ||
    name.length > 512 ||
    /[\\:\x00-\x1f\x7f]/.test(name) ||
    name
      .split("/")
      .some(
        (x) =>
          !x ||
          x.startsWith(".") ||
          x.trim() !== x ||
          x === "node_modules" ||
          x === "target" ||
          x === "__proto__",
      )
  )
    throw Error("Invalid project path " + name);
  return name;
}
export function textFile(name) {
  return /\.(?:cpp|hpp|rs|json|lock|css|html|js|mjs|ts|jsx|tsx|graphql|md|svg|toml|txt)$|\/(?:_csp|_spa)$/.test(
    name,
  );
}
export function byteCount(files) {
  return [...files.values()].reduce((a, b) => a + b.length, 0);
}
// SHA-256 of a canonical list of paths and per-file digests. This is a local
// review fingerprint. Files computes the chain folder CID independently.
export const digest = async (bytes) =>
  Array.from(
    new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)),
    (b) => b.toString(16).padStart(2, "0"),
  ).join("");
export async function fingerprintInputs(names, digestFor) {
  const list = await Promise.all(
    [...new Set(names)]
      .sort()
      .map(async (key) => [safePath(key), await digestFor(key)]),
  );
  return digest(new TextEncoder().encode(JSON.stringify(list)));
}
export function fingerprint(files) {
  return fingerprintInputs(files.keys(), (path) => digest(files.get(path)));
}
