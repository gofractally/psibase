// THE PLUGIN UPGRADE WALK'S PROXY (plugin-upgrade.mjs starts it and stops it by its pid), a process of its own: a
// browser or a command line that is given it asks for the chain's names here and nowhere else, so NO NAME SERVER IS
// ASKED for a name that is not under `.localhost`. A CONNECT for one of the chain's names at the chain's port is
// taken to the node on this machine, and the TLS inside goes through untouched: no page, no transaction and no
// answer is read or carried in the clear here. EVERY OTHER NAME IS REFUSED, and written down, one line each, in the
// file named. It listens on this machine only.
//
// (As packages/system/MultiAuth/ui/e2e/proxy.mjs, which this follows; here the names and ports are arguments.)
//
//       node plugin-upgrade-proxy.mjs <the chain's host> <the chain's port> <the port to listen on> <the file the refusals are written to>
import fs from "node:fs";
import net from "node:net";

const [host, port, listen, refusals] = [process.argv[2], Number(process.argv[3]), Number(process.argv[4]), process.argv[5]];
if (!host || !port || !listen || !refusals) {
    console.error("usage: node plugin-upgrade-proxy.mjs <the chain's host> <the chain's port> <the port to listen on> <the file the refusals are written to>");
    process.exit(2);
}
const server = net.createServer((client) => {
    client.once("data", (first) => {
        const line = first.toString("latin1").split("\r\n")[0];
        const [, name, asked] = /^CONNECT ([^:\s]+):(\d+) HTTP\/1\.[01]$/.exec(line) ?? [];
        if (!name || !(name === host || name.endsWith(`.${host}`)) || Number(asked) !== port) {
            fs.appendFileSync(refusals, `${new Date().toISOString()} ${line.slice(0, 160)}\n`);
            client.end("HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n");
            return;
        }
        const node = net.connect(port, "127.0.0.1", () => {
            client.write("HTTP/1.1 200 Connection Established\r\n\r\n");
            node.pipe(client);
            client.pipe(node);
        });
        node.on("error", () => client.destroy());
        client.on("error", () => node.destroy());
    });
    client.on("error", () => undefined);
});
server.on("error", (e) => {
    console.error(`proxy: ${e.message}`);
    process.exit(1);
});
server.listen(listen, "127.0.0.1", () => console.log(`proxy: 127.0.0.1:${listen} takes ${host} and its names to 127.0.0.1:${port}`));
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => process.exit(0));
