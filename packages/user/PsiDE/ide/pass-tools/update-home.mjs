// Refresh only the inlined upstream pass and QR routines for the standalone host.
// Run `node pass-tools/update-home.mjs ../psibase` from the PsiDE source root.
import { createRequire } from "node:module";
import { readFile, writeFile } from "node:fs/promises";
import { resolve } from "node:path";
const source = resolve(process.argv[2] || "../psibase");
const req = createRequire(
  resolve(source, "packages/user/Home/ui/package.json"),
);
if (!process.versions.pnp) req(resolve(source, ".pnp.cjs")).setup();
const esbuild = createRequire(req.resolve("vite"))("esbuild");
const marker =
  "// Generated from the Psibase Home and Invite sources by pass-tools/update-home.mjs";
const file = new URL("../pass-broker.mjs", import.meta.url);
const before = (await readFile(file, "utf8")).split(marker)[0].trimEnd();
const build = await esbuild.build({
  absWorkingDir: source,
  stdin: {
    contents: [
      'export {makeKey, present, remaining} from "./Home/ui/src/pass-crypto.ts";',
      'export {qr, qrElement} from "./Invite/ui/src/qr.ts";',
    ].join("\n"),
    resolveDir: resolve(source, "packages/user"),
  },
  write: false,
  bundle: true,
  target: "es2022",
  format: "esm",
  platform: "browser",
  legalComments: "inline",
});
const [body, exports] = build.outputFiles[0].text.split("\nexport {");
if (!exports?.includes("present")) throw Error("Unexpected Home bundle");
await writeFile(
  file,
  [
    before,
    "",
    marker,
    "// MIT license in sdk/PSIBASE-LICENSE.",
    body.trimEnd(),
    "",
  ].join("\n"),
);
