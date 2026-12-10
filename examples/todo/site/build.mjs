// Copies the page's two plain files beside the compiled script. There is no
// bundler: `tsc` turns src/todo.ts into dist/todo.js, and that is the build.
import { copyFileSync, mkdirSync } from "node:fs";

mkdirSync("dist", { recursive: true });
for (const file of ["index.html", "style.css"]) copyFileSync(file, `dist/${file}`);
