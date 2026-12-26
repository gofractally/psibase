// SDK maintainer tool. Measure reads with the entire authenticated graph
// mounted. The output affects prefetching only and never removes a file.
import { writeFile, rename } from "node:fs/promises";
import { join, resolve } from "node:path";
import { home, readTree } from "./host.mjs";
import { buildCargo } from "./cargo.mjs";
import { createProject } from "./project.mjs";
import { selectImplementation } from "./app-view.mjs";

const used = new Set();
async function measure(project) {
  await buildCargo(project, console.log, hash => used.add(hash));
}
const paths = process.argv.slice(2);
if (paths.length) {
  for (const path of paths) await measure(await readTree(resolve(path)));
} else {
  const tickets = await readTree(join(home, "examples/tickets"));
  for (const language of ["rust", "cpp"]) {
    selectImplementation(tickets, language);
    await measure(tickets);
  }
  await measure(await createProject("give", "funding"));
}
const output = join(home, "sdk/cargo/prefetch.json");
await writeFile(output + ".new", JSON.stringify([...used].sort(), null, 2) + "\n");
await rename(output + ".new", output);
console.log("Prefetching", used.size, "inputs. The complete SDK remains available.");
