// ASSEMBLES THE SITE: the page's own files and the three library files it
// loads, into the folder the package takes as the site
// (`../client-plugin/dist`, beside the plugin and the terminal view).
// Nothing is bundled or changed but ONE THING: the libraries name each
// other by package name, which a browser resolves only with an import map
// (an inline script, which the site's policy does not allow), so those
// names are rewritten to the files beside them.
//
// NOTHING OF `mock/` OR `test/` GOES IN: the list below is the whole site.
//   node build.mjs [out folder]
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { mp4boxFiles } from "./libs.mjs";

const ui = path.dirname(fileURLToPath(import.meta.url));
// (The libraries' built files, kept in `vendor/` byte for byte: `vendor/VENDORED.md` says which, from where, and their hashes.)
export const PAGE = ["index.html", "src/main.mjs", "src/app.mjs", "src/real.mjs", "src/player.mjs", "src/blocks.mjs", "src/block-loader.mjs", "src/cut.mjs", "src/cutting.mjs", "src/cut-worker.mjs", "src/p2p-config.mjs", "src/sharing.mjs", "src/turn.mjs", "src/words.mjs", "src/style.css"];
export const VENDOR = ["vendor/hls.mjs", "vendor/p2p-hlsjs.mjs", "vendor/p2p-core.mjs"];
const NAMES = { "hls.js": "./hls.mjs", "p2p-media-loader-hlsjs": "./p2p-hlsjs.mjs", "p2p-media-loader-core": "./p2p-core.mjs", "p2p-media-loader-core/hls": "./p2p-core.mjs" };

export const build = (out = path.join(ui, "../client-plugin/dist")) => {
    const put = (name, bytes) => {
        const to = path.join(out, name);
        fs.mkdirSync(path.dirname(to), { recursive: true });
        fs.writeFileSync(to, bytes);
    };
    for (const name of PAGE) put(name, fs.readFileSync(path.join(ui, name)));
    for (const name of VENDOR) {
        // (Only a statement that begins a line: `import … from "name"`, `export … from "name"`, `import "name"`.)
        const text = fs.readFileSync(path.join(ui, name), "utf8").replace(/^((?:import|export)\b[^;'"\n]*?\bfrom\s*|import\s*)(["'])([^"'\n]+)\2/gm, (whole, head, quote, named) => {
            if (named.startsWith(".")) return whole;
            if (!(named in NAMES)) throw new Error(`${name} imports ${named}, which the site does not have`);
            return `${head}${quote}${NAMES[named]}${quote}`;
        });
        put(name, text.replace(/\n\/\/# sourceMappingURL=.*\s*$/, "\n"));
    }
    // The cutter's library: mp4box's own browser files, from the package yarn installed.
    for (const [name, text] of Object.entries(mp4boxFiles())) put(`vendor/mp4box/${name}`, text);
    return out;
};

if (import.meta.url === `file://${process.argv[1]}`) console.log(build(process.argv[2]));
