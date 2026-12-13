// A LINE WITH A ROUND-TRIP TIME, on one machine, for the browser scripts: a
// TCP relay in front of the node that holds every chunk, each way, for half
// the round trip.
//
//   const relay = await startRelay({ target: <the node's port>, rtt: 150 });
//   ... the browser is sent to https://<app>.<host>:${relay.port}/ ...
//   await relay.close();
//
// WHY A RELAY AND NOT THE BROWSER'S OWN THROTTLING: the DevTools setting
// delays a page's HTTP responses only. It does not delay a connection's
// handshakes, a shared worker's requests or a socket's frames, and a fault
// that needs a slow line (a request that must finish before the page that
// made it navigates or closes) hides behind it.
//
// TLS PASSES THROUGH UNTOUCHED: the bytes are relayed as they are, so the
// browser still sees the node's own certificate and host names, and only
// the port in the address differs.
//
//   - every chunk, each way, is held rtt/2;
//   - a new connection's first bytes are held one more rtt (the TCP
//     handshake a real line would have had);
//   - so a request on a new connection costs 3 rtt (TCP, TLS 1.3, the
//     request) and on an open one 1 rtt.
import net from "node:net";

/** One direction of one connection: what is written to `to`, in order, each piece no sooner than its time. */
const lane = (to) => {
    const queue = [];
    let timer = null;
    let last = 0;
    const drain = () => {
        timer = null;
        const now = Date.now();
        while (queue.length && queue[0].at <= now) {
            const next = queue.shift();
            if (to.destroyed) continue;
            if (next.end) to.end();
            else to.write(next.buf);
        }
        if (queue.length) timer = setTimeout(drain, Math.max(0, queue[0].at - Date.now()));
    };
    return (at, buf, end) => {
        at = Math.max(at, last);
        last = at;
        queue.push({ at, buf, end });
        if (!timer) timer = setTimeout(drain, Math.max(0, queue[0].at - Date.now()));
    };
};

/**
 * Starts a relay from a free port of this machine to `target` (the node's
 * port) with a round trip of `rtt` milliseconds. Gives its `port`, how many
 * connections it has `accepted()`, and `close()`, which ends every
 * connection it carries.
 */
export const startRelay = ({ target, rtt = 0 }) =>
    new Promise((resolve, reject) => {
        let accepted = 0;
        const open = new Set();
        const server = net.createServer((client) => {
            accepted++;
            client.setNoDelay(true);
            const born = Date.now();
            const node = net.connect({ host: "127.0.0.1", port: target });
            node.setNoDelay(true);
            open.add(client).add(node);
            const pipe = (from, to, up) => {
                const put = lane(to);
                from.on("data", (buf) => {
                    let at = Date.now() + rtt / 2;
                    // (The handshake: what the browser sends first leaves one round trip after the connection was asked for.)
                    if (up) at = Math.max(at, born + rtt + rtt / 2);
                    put(at, buf, false);
                });
                from.on("end", () => put(Date.now() + rtt / 2, null, true));
                from.on("error", () => to.destroy());
            };
            pipe(client, node, true);
            pipe(node, client, false);
            client.on("close", () => {
                open.delete(client);
                setTimeout(() => node.destroy(), rtt / 2 + 50);
            });
            node.on("close", () => {
                open.delete(node);
                setTimeout(() => client.destroy(), rtt / 2 + 50);
            });
        });
        server.on("error", reject);
        server.listen(0, "127.0.0.1", () =>
            resolve({
                port: server.address().port,
                rtt,
                accepted: () => accepted,
                close: () =>
                    new Promise((done) => {
                        for (const socket of open) socket.destroy();
                        server.close(() => done());
                    }),
            }),
        );
    });
