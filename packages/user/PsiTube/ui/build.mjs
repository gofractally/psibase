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

const ui = path.dirname(fileURLToPath(import.meta.url));
// (The libraries as fetched for the proof: hls.js 1.7.5, p2p-media-loader 5.0.0. No second copy is fetched.)
const modules = path.join(ui, "../proof/node_modules");
export const PAGE = ["index.html", "src/main.mjs", "src/app.mjs", "src/real.mjs", "src/player.mjs", "src/blocks.mjs", "src/block-loader.mjs", "src/p2p-config.mjs", "src/sharing.mjs", "src/words.mjs", "src/style.css"];
const VENDOR = {
    "vendor/hls.mjs": "hls.js/dist/hls.mjs",
    "vendor/p2p-hlsjs.mjs": "p2p-media-loader-hlsjs/dist/p2p-media-loader-hlsjs.es.js",
    "vendor/p2p-core.mjs": "p2p-media-loader-core/dist/p2p-media-loader-core-hls.es.js",
};
const NAMES = { "hls.js": "./hls.mjs", "p2p-media-loader-hlsjs": "./p2p-hlsjs.mjs", "p2p-media-loader-core": "./p2p-core.mjs", "p2p-media-loader-core/hls": "./p2p-core.mjs" };

export const build = (out = path.join(ui, "../client-plugin/dist")) => {
    const put = (name, bytes) => {
        const to = path.join(out, name);
        fs.mkdirSync(path.dirname(to), { recursive: true });
        fs.writeFileSync(to, bytes);
    };
    for (const name of PAGE) put(name, fs.readFileSync(path.join(ui, name)));
    for (const [name, from] of Object.entries(VENDOR)) {
        // (Only a statement that begins a line: `import … from "name"`, `export … from "name"`, `import "name"`.)
        const text = fs.readFileSync(path.join(modules, from), "utf8").replace(/^((?:import|export)\b[^;'"\n]*?\bfrom\s*|import\s*)(["'])([^"'\n]+)\2/gm, (whole, head, quote, named) => {
            if (named.startsWith(".")) return whole;
            if (!(named in NAMES)) throw new Error(`${from} imports ${named}, which the site does not have`);
            return `${head}${quote}${NAMES[named]}${quote}`;
        });
        put(name, text.replace(/\n\/\/# sourceMappingURL=.*\s*$/, "\n"));
    }
    return out;
};

if (import.meta.url === `file://${process.argv[1]}`) console.log(build(process.argv[2]));
