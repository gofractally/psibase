// THE WALK'S PROXY, a process of its own (the keeper starts it and stops it by its pid; chain.mjs): a browser or a
// command line that is given it asks for the chain's names here and nowhere else, so no name server is asked. A
// CONNECT for one of the chain's names at the chain's port is taken to the node on this machine, and the TLS inside
// goes through untouched: no page, no transaction and no answer is read or carried in the clear here. EVERY OTHER
// NAME IS REFUSED, and written down, one line each, in the file named. It listens on this machine only.
//
//       node proxy.mjs <the file the refusals are written to>
import fs from "node:fs";
import net from "node:net";
import { HOST, PORT, PROXY_PORT } from "./chain-lib.mjs";

const refusals = process.argv[2];
if (!refusals) {
    console.error("usage: node proxy.mjs <the file the refusals are written to>");
    process.exit(2);
}
const server = net.createServer((client) => {
    client.once("data", (first) => {
        const line = first.toString("latin1").split("\r\n")[0];
        const [, name, port] = /^CONNECT ([^:\s]+):(\d+) HTTP\/1\.[01]$/.exec(line) ?? [];
        if (!name || !(name === HOST || name.endsWith(`.${HOST}`)) || Number(port) !== PORT) {
            fs.appendFileSync(refusals, `${new Date().toISOString()} ${line.slice(0, 160)}\n`);
            client.end("HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n");
            return;
        }
        const node = net.connect(PORT, "127.0.0.1", () => {
            client.write("HTTP/1.1 200 Connection Established\r\n\r\n");
            node.pipe(client);
            client.pipe(node);
        });
        node.on("error", () => client.destroy());
        client.on("error", () => node.destroy());
    });
    client.on("error", () => undefined);
});
server.listen(PROXY_PORT, "127.0.0.1", () => console.log(`proxy: 127.0.0.1:${PROXY_PORT} takes ${HOST} and its names to 127.0.0.1:${PORT}`));
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => process.exit(0));
