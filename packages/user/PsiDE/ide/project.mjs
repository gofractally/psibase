// The same text files are included by the account plugin and by both hosts.
import { safePath } from "./files.mjs";
const valid = (value) =>
  /^[a-z][a-z0-9-]{0,23}$/.test(value) &&
  !value.includes("--") &&
  !value.endsWith("-") &&
  !value.startsWith("x-");
const utf8 = new TextEncoder();
export async function localInput(name) {
  const url = new URL("./" + safePath(name), import.meta.url);
  if (url.protocol === "file:") {
    const { readFile } = await import("node:fs/promises");
    return new Uint8Array(await readFile(url));
  }
  const r = await fetch(url);
  if (!r.ok) throw Error("Missing SDK input " + name);
  return new Uint8Array(await r.arrayBuffer());
}
export async function createProject(account, template = "react") {
  if (!["react", "rust", "cpp", "funding"].includes(template))
    throw Error("Choose react, rust or cpp.");
  if (template === "funding" && account !== "give") throw Error("The funding SDK profile targets @give.");
  if (typeof account !== "string" || !valid(account))
    throw Error(
      "Use a primary app name of up to 24 lowercase letters, digits and single hyphens, starting with a letter. The x- prefix is reserved.",
    );
  const decode = (bytes) =>
    new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  // Match the terminal wizard exactly. Expand paths before sorting so even
  // names beginning with a digit after a hyphen keep the same archive order.
  const stem = account.replaceAll("-", "_");
  const title = account
    .split("-")
    .map((part) => part[0].toUpperCase() + part.slice(1))
    .join("");
  const expand = (value) =>
    value
      .replaceAll("__ACCOUNT__", account)
      .replaceAll("__MODULE__", stem)
      .replaceAll("__APP__", title);
  const names = JSON.parse(
    decode(await localInput("templates/" + template + ".json")),
  );
  const items = await Promise.all(
    names.map(async (name) => {
      const raw = await localInput(
        "templates/" + template + "/" + safePath(name),
      );
      const path = safePath(expand(name));
      if (/\.(?:jpg|png|webp)$/.test(name)) return [path, raw];
      return [path, utf8.encode(expand(decode(raw)))];
    }),
  );
  const files = new Map(items.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
  if (files.size !== items.length) throw Error("Duplicate template path.");
  return files;
}
