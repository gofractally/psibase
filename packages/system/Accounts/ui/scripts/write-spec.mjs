// Writes ../SPEC.md from the one table (src/spec-status.ts). `yarn mock` runs it first.
// (Node 22 runs the table's TypeScript as it is: it has types only.)
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { specMarkdown } from "../src/spec-status.ts";

const to = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../SPEC.md");
fs.writeFileSync(to, specMarkdown());
console.log(`wrote ${to}`);
