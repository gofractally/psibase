// walk-proxy.mjs: THE PROXY OF THE WALKS THAT TAKE THE NETWORK AWAY FROM THE BROWSER (live.mjs, launcher.mjs: their
// WALK_BLOCK, WALK_RELAYS and WALK_PROXY). It stands between the walk's browser and a node that is running on this
// machine, and refuses what the walk's BLOCK FILE names: a host a line; "*": every host. The walk writes the file
// (in place, as `fs.writeFileSync` does); nothing else tells the proxy anything. Started and stopped by
// ./with-proxy.mjs; checked without a node by ./walk-proxy.selftest.mjs.
//
// WHAT IT LISTENS ON, 127.0.0.1 only, and nothing else:
//   - RELAYS (Chromium, which is told the chain's names as ports of this machine): a port each. A connection to a
//     relay is passed to the node AS IT IS, byte for byte: the TLS is the browser's own with the node (the walk pins
//     the node's certificate), and the relay reads none of it. The relay "*" is every host's; a host that is to be
//     refused BY ITSELF has a relay of its own (Chromium keeps one connection for several names of one address and
//     port, so a name is not to be told apart on a shared one).
//   - ONE CONNECT-ONLY PROXY (WebKit, which cannot be told names): `CONNECT <name>:<the chain's port>` for a name of
//     the chain is a tunnel to the node; any other request, and any other name, is closed without an answer. No name
//     is looked up, and nothing leaves the machine.
// ONLY TLS IS PASSED ON, by either: what a connection sends first must be a TLS handshake record, or it is closed
// and the node hears nothing of it. No request is read, served or forwarded.
// THIS IS INSIDE THE RULE "NO PLAIN HTTP ON ANY TCP PORT" (ruled 2026-12-20): the rule is about plain HTTP, and the
// relays are loopback only, pass a connection on byte for byte only when it opens with a TLS handshake, and read,
// serve and forward nothing as a request. A listener here that answered or forwarded a request would break it.
//
// REFUSED means: a connection is reset when it first says something (a tunnel is never said to be up), and EVERY
// CONNECTION THAT IS OPEN IS CUT the moment the file names its host (the file is watched; nothing is asked on a
// clock). A relay goes by its own name, the proxy by the name the CONNECT gave. Taken off the file, the host passes
// again.
import fs from "node:fs";
import net from "node:net";

/** The hosts a block file names: a line each; "*": all. */
export const namedIn = (text) => new Set(text.split("\n").map((line) => line.trim()).filter(Boolean));
const refuses = (named, name) => named.has("*") || named.has(name);
/** A TLS record of the handshake kind: the first byte of what a browser sends first on a connection to the node. */
const HANDSHAKE = 22;

/**
 * The proxy, up: `{ relays: { <name>: <port> }, connect: <port> | undefined, close }`.
 *   chain      the chain's host name: it and every `<app>.<chain>` are the node (the CONNECT proxy's rule)
 *   port       the chain's https port, as the browser names it
 *   node       where the node listens: [{ host: "127.0.0.1", port }] (the self-test: a socket's `{ path }`)
 *   blockFile  the walk's block file (made empty where it is not there)
 *   relays     { "*": <port>, "<a host>": <port> }: a relay each (0: a free port)
 *   connect    the CONNECT-only proxy's port (0: a free one); left out: none
 */
export const startWalkProxy = async ({ chain, port, node = { host: "127.0.0.1", port }, blockFile, relays = {}, connect }) => {
    if (!fs.existsSync(blockFile)) fs.writeFileSync(blockFile, "");
    /** What the file names now. (A file that is gone names nothing.) */
    const named = () => {
        try {
            return namedIn(fs.readFileSync(blockFile, "utf8"));
        } catch {
            return new Set();
        }
    };
    /** Every connection a browser has here, and the ones that are through to the node, each under its name. */
    const clients = new Set();
    const through = new Set();

    /** What `client` sent first, `first`, and all that follows, to the node and back; cut from either end. */
    const pass = (client, name, first) => {
        if (refuses(named(), name)) return void client.resetAndDestroy();
        if (first[0] !== HANDSHAKE) return void client.destroy();
        const upstream = net.connect(node);
        const one = { name, cut: () => (through.delete(one), client.destroy(), upstream.destroy()) };
        through.add(one);
        for (const end of [client, upstream]) end.on("error", one.cut).on("close", one.cut);
        upstream.write(first);
        client.pipe(upstream).pipe(client);
    };
    const listen = (at, heard) =>
        new Promise((up, failed) => {
            const server = net.createServer((client) => {
                clients.add(client);
                client.on("close", () => clients.delete(client)).on("error", () => client.destroy());
                heard(client);
            });
            server.once("error", (e) => failed(new Error(`the walks' proxy cannot listen on 127.0.0.1:${at}: ${e.message}`)));
            server.listen({ host: "127.0.0.1", port: at }, () => up(server));
        });

    const servers = [];
    const ports = {};
    for (const [name, at] of Object.entries(relays)) {
        const server = await listen(at, (client) => client.once("data", (first) => pass(client, name, first)));
        servers.push(server);
        ports[name] = server.address().port;
    }
    let connectPort;
    if (connect !== undefined) {
        const server = await listen(connect, (client) => {
            let head = Buffer.alloc(0);
            const more = (chunk) => {
                head = Buffer.concat([head, chunk]);
                const end = head.indexOf("\r\n\r\n");
                if (end < 0) return void (head.length > 8192 && client.destroy());
                client.off("data", more);
                const [, name, to] = /^CONNECT ([^\s:]+):(\d+) HTTP\/1\.[01]\r\n/.exec(head.toString("latin1")) ?? [];
                const ours = !!name && (name === chain || name.endsWith(`.${chain}`)) && Number(to) === port;
                if (!ours) return void client.destroy();
                if (refuses(named(), name)) return void client.resetAndDestroy();
                client.write("HTTP/1.1 200 Connection Established\r\n\r\n");
                const early = head.subarray(end + 4);
                if (early.length) pass(client, name, early);
                else client.once("data", (first) => pass(client, name, first));
            };
            client.on("data", more);
        });
        servers.push(server);
        connectPort = server.address().port;
    }

    // THE FILE IS WATCHED: when it changes, every connection that is through under a name it now refuses is cut.
    const watcher = fs.watch(blockFile, () => {
        const now = named();
        for (const one of [...through]) if (refuses(now, one.name)) one.cut();
    });

    /** The end: nothing listens any more, and every connection that is open is closed. */
    const close = () => {
        watcher.close();
        for (const server of servers) server.close();
        for (const client of [...clients]) client.destroy();
    };
    return { relays: ports, connect: connectPort, close };
};
