// Regenerate the directly served development copy with the release compiler.
import { readFile, writeFile } from "node:fs/promises";
import { editorSources } from "./site-sources.mjs";
import { emitModule } from "./typecheck.mjs";
for (const [runtime, source] of editorSources) {
  const url = file => new URL(file, import.meta.url);
  const module = await emitModule(source, await readFile(url(source)));
  if (process.argv.includes("--check")) {
    if (!(await readFile(url(runtime))).equals(module)) throw Error("Outdated " + runtime);
  } else await writeFile(url(runtime),module);
}
