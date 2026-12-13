// The mock's server: this folder's own files on 127.0.0.1, nothing built.
//   node mock/serve.mjs [port]
// `/common/common-lib.js` is common-lib's own `settings.ts` with its types
// taken off (the node serves the whole library there; the page uses
// `openSettings` of it and nothing else yet). `/common/preferences.js` is
// answered EMPTY: on a node it is the library's script that holds the page
// to the person's Dark / Auto / Light; here the device's own scheme shows,
// which is what Auto is.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { stripTypeScriptTypes } from "node:module";
import { fileURLToPath } from "node:url";

const ui = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
const SETTINGS_TS = path.join(ui, "../../CommonApi/common/packages/common-lib/src/settings.ts");
const TYPES = { ".html": "text/html", ".mjs": "text/javascript", ".css": "text/css" };

export const serve = async (port = 0) => {
    const server = http.createServer((request, response) => {
        const send = (status, type, body) => response.writeHead(status, { "Content-Type": type, "Cache-Control": "no-store" }).end(body);
        const at = new URL(request.url, "http://x").pathname;
        if (at === "/common/common-lib.js") return send(200, "text/javascript", stripTypeScriptTypes(fs.readFileSync(SETTINGS_TS, "utf8")));
        if (at === "/common/preferences.js") return send(200, "text/javascript", "");
        const file = at === "/" ? "mock/index.html" : at.slice(1);
        const full = path.join(ui, file);
        // Only this folder's src and mock, by name.
        if (!/^(src|mock)\/[a-z-]+\.(html|mjs|css)$/.test(file) || !fs.existsSync(full)) return send(404, "text/plain", "");
        send(200, TYPES[path.extname(full)], fs.readFileSync(full));
    });
    await new Promise((done) => server.listen(port, "127.0.0.1", done));
    return { origin: `http://127.0.0.1:${server.address().port}`, close: () => new Promise((done) => (server.closeAllConnections(), server.close(done))) };
};

if (import.meta.url === `file://${process.argv[1]}`) console.log((await serve(Number(process.argv[2] ?? 8291))).origin);
