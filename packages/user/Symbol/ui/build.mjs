// The page is plain modules with no dependencies: building it is a copy
// into dist/, which the package serves.
import { cp, mkdir, rm } from 'node:fs/promises';
const at = path => new URL(path, import.meta.url);
await rm(at('./dist'), { recursive: true, force: true });
await mkdir(at('./dist/src'), { recursive: true });
for (const file of ['index.html', 'style.css']) await cp(at(file), at(`dist/${file}`));
await cp(at('./src'), at('./dist/src'), { recursive: true });
console.log('Built symbol UI → dist/');
