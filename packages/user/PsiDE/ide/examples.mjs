import { writeFile, readFile, readdir } from "node:fs/promises";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
const dir = fileURLToPath(new URL("./examples/", import.meta.url));
const examples = [];
for (const [folder, name, account, summary] of [
  [
    "headcount",
    "Headcount",
    "headcount",
    "Count admissions and track room capacity on this device.",
  ],
  [
    "gate",
    "Fresh Gate",
    "freshgate",
    "Test ticket expiration with a Rust module running in your browser.",
  ],
  ["tickets", "Tickets"],
  ["oneseat", "One Seat"],
]) {
  const root = join(dir, folder);
  const save = (f, s) =>
    writeFile(
      join(root, f),
      typeof s === "string" ? s : JSON.stringify(s, null, 2) + "\n",
    );
  if (folder !== "tickets" && folder !== "oneseat") {
    const policy =
      "default-src 'self';script-src 'self' 'wasm-unsafe-eval';style-src 'self' 'unsafe-inline';frame-ancestors 'self' home.{{root}};base-uri 'none';form-action 'none';object-src 'none';";
    await save("pside.json", {
      name,
      entry: "src/main.tsx",
      ...(folder === "gate" ? { rust: "src/check.rs" } : {}),
    });
    await save("release/psibase.json", {
      account,
      site: { "single-page": false, "content-policy": policy },
    });
    await save("release/site/_csp", policy + "\n");
    await save("release/profile.json", { name, category: "tools", summary });
    await save(
      "release/terms-of-service.md",
      "This example stores no records on the network. Reloading the page resets the demonstration.\n",
    );
    await save(
      "index.html",
      '<!doctype html>\n<html lang="en"><head>\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width,initial-scale=1">\n<title>' +
        name +
        '</title>\n</head><body>\n<div id="root"></div>\n<script type="module" src="/src/main.tsx"></script>\n</body></html>\n',
    );
  }
  const files = (await readdir(root, { recursive: true, withFileTypes: true }))
    .filter((f) => f.isFile())
    .map((f) =>
      relative(root, join(f.parentPath, f.name)).replaceAll("\\", "/"),
    )
    .sort();
  examples.push({ folder, name, files });
}
await writeFile(
  join(dir, "index.json"),
  JSON.stringify(examples, null, 2) + "\n",
);
