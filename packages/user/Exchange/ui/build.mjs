import { cp, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
await rm(new URL('./dist', import.meta.url), { recursive: true, force: true });
await mkdir(new URL('./dist/src', import.meta.url), { recursive: true });
for (const file of ['index.html', 'style.css']) await cp(new URL(file, import.meta.url), new URL(`dist/${file}`, import.meta.url));
await cp(new URL('./src', import.meta.url), new URL('./dist/src', import.meta.url), { recursive: true });
// "Your account at this app" has an address of its own, /account, which the
// wallet links to. The site serves a directory's index.html for the
// directory's path, so the page is there too, its own files named from the
// root (the same page: it reads the address and shows the account view).
// Nothing else changes for a path that is not a file: it is still not found.
const page = await readFile(new URL('./index.html', import.meta.url), 'utf8');
await mkdir(new URL('./dist/account', import.meta.url), { recursive: true });
await writeFile(new URL('./dist/account/index.html', import.meta.url), page.replaceAll('="./', '="/'));
console.log('Built exchange UI → dist/');
