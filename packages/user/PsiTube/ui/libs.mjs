// THE CUTTER'S LIBRARY AS THE SITE CARRIES IT: mp4box's own browser build (its entry and the files that entry
// imports, found by following the imports), read from the package yarn installed (`yarn.lock` binds its bytes).
// Nothing is bundled or changed but the last line of each, which names a source map the site does not carry.
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ui = path.dirname(fileURLToPath(import.meta.url));
export const MP4BOX = "mp4box.all.mjs";

/** name -> text, the entry (`MP4BOX`) among them. */
export const mp4boxFiles = () => {
    const require = createRequire(path.join(ui, "package.json"));
    // (The repository installs with yarn's Plug'n'Play: packages are read from its cache through its own resolver.)
    require(path.join(ui, "../../../../.pnp.cjs")).setup();
    const dist = path.dirname(require.resolve("mp4box"));
    const files = {};
    const take = (name) => {
        if (name in files) return;
        if (!/^[A-Za-z0-9._-]+\.mjs$/.test(name)) throw new Error(`mp4box imports ${name}, which is not a file beside it`);
        files[name] = fs.readFileSync(path.join(dist, name), "utf8").replace(/\n\/\/# sourceMappingURL=.*\s*$/, "\n");
        for (const [, to] of files[name].matchAll(/^(?:import|export)\b[^;'"\n]*?\bfrom\s*["']([^"'\n]+)["']/gm)) {
            if (!to.startsWith("./")) throw new Error(`mp4box's ${name} imports ${to}, which the site does not have`);
            take(to.slice(2));
        }
    };
    take(MP4BOX);
    return files;
};

/** The library, loaded in node from those same files (written to `folder`). */
export const mp4boxInNode = async (folder) => {
    for (const [name, text] of Object.entries(mp4boxFiles())) fs.writeFileSync(path.join(folder, name), text);
    return import(path.join(folder, MP4BOX));
};
