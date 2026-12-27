// outside-hosts-server.mjs: THE "OUTSIDE HOST" OF outside-hosts-node.mjs, AND THE WALK'S OWN WAY TO IT. Both are
// this process's (the walk's): they are up while the walk runs and gone with it, and `close` ends them before that.
//
// THE SERVER (`startOutside`): https, and nothing else, on 127.0.0.1, one listener for each port named, under a
// NAME of its own that is no name of the chain's. Its certificate is made here with the system's openssl: one key,
// one self-signed leaf for the name and every name under it, in the folder it is given. NO TRUST STORE IS TOUCHED:
// the walk tells its own headless browser that leaf's public key (Chromium), or that browser is one that accepts
// any certificate (Playwright's WebKit, as for the chain's own).
//   - IT RECORDS EVERY REQUEST IT GETS, whole: the port it came in at, the method, the address, every header.
//   - IT ANSWERS AS OPENLY AS A SERVER CAN: `Access-Control-Allow-Origin` with the asking origin itself, credentials
//     allowed, every method and header allowed in a preflight. So nothing of the server's stops a request or the
//     reading of its answer: what the walk sees stopped was stopped by the network's own client.
//   - Its answer to a request names that request (`heard <method> <address> at <port> #<n>`): what a page shows of
//     an answer can be laid beside the one request it answers.
//
// THE PROXY (`startConnectProxy`), for Playwright's WebKit, which cannot be told that a name is this machine: a
// CONNECT-ONLY proxy on 127.0.0.1. `CONNECT <name>:<port>` for a name and a port it was given is a tunnel to that
// port of this machine, and ONLY TLS IS PASSED ON: what the browser sends first in the tunnel must be a TLS
// handshake record, or the tunnel is cut. Any other name or port, and anything that is not a CONNECT, is closed with
// no answer and written down (`refused`). It reads, serves and forwards no request. No name is looked up by
// anything: no name server is asked.
import { execFileSync } from "node:child_process";
import { X509Certificate, createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import net from "node:net";
import path from "node:path";

const listening = (server, port) => new Promise((up, fail) => server.once("error", fail).listen(port, "127.0.0.1", up));
const closed = (server) =>
    new Promise((done) => {
        server.close(() => done());
        server.closeAllConnections?.();
    });

/**
 * The server, up: `{ name, ports, spki, record, close }`.
 *   name   the host's name (two labels or more); every name under it is the same server
 *   ports  the ports it listens on, at 127.0.0.1
 *   dir    a folder of the walk's own, for the key and the certificate
 * `spki`: the SHA-256 of the certificate's public key, in base64 (what Chromium is told). `record`: every request
 * heard so far, in the order heard.
 */
export const startOutside = async ({ name, ports, dir }) => {
    const key = path.join(dir, "outside.key"), cert = path.join(dir, "outside.pem"); // prettier-ignore
    execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", key], { stdio: "ignore" });
    execFileSync(
        "openssl",
        ["req", "-x509", "-new", "-key", key, "-days", "2", "-subj", `/CN=${name}`, "-addext", `subjectAltName=DNS:${name},DNS:*.${name}`, "-addext", "basicConstraints=critical,CA:FALSE", "-addext", "keyUsage=critical,digitalSignature", "-addext", "extendedKeyUsage=serverAuth", "-out", cert],
        { stdio: "ignore" },
    );
    const pem = fs.readFileSync(cert);
    const spki = createHash("sha256").update(new X509Certificate(pem).publicKey.export({ type: "spki", format: "der" })).digest("base64");
    const record = [];
    const answer = (port) => (request, reply) => {
        const n = record.length + 1;
        record.push({ n, at: Date.now(), port, method: request.method, url: request.url, host: request.headers.host ?? "", headers: { ...request.headers } });
        const origin = request.headers.origin;
        const open = { "Access-Control-Allow-Origin": origin ?? "*", ...(origin ? { "Access-Control-Allow-Credentials": "true", Vary: "Origin" } : {}), "Cache-Control": "no-store" };
        request.resume();
        if (request.method === "OPTIONS") {
            reply.writeHead(204, { ...open, "Access-Control-Allow-Methods": "GET, POST, OPTIONS", "Access-Control-Allow-Headers": request.headers["access-control-request-headers"] ?? "*", "Access-Control-Max-Age": "0" });
            return void reply.end();
        }
        reply.writeHead(200, { ...open, "Content-Type": "text/plain; charset=utf-8" });
        reply.end(`heard ${request.method} ${request.url} at ${port} #${n}`);
    };
    const servers = [];
    try {
        for (const port of ports) {
            const server = https.createServer({ key: fs.readFileSync(key), cert: pem }, answer(port));
            // (A connection that is no TLS, or that breaks off: nothing is answered, nothing is recorded.)
            server.on("tlsClientError", () => undefined);
            server.on("clientError", (_, socket) => socket.destroy());
            await listening(server, port);
            servers.push(server);
        }
    } catch (e) {
        await Promise.all(servers.map(closed));
        throw new Error(`the outside server could not listen on 127.0.0.1 (${e.message}): is the port taken?`);
    }
    return { name, ports: [...ports], spki, record, close: () => Promise.all(servers.map(closed)) };
};

/** A TLS record of the handshake kind: the first byte of what a browser sends first in a tunnel. */
const HANDSHAKE = 22;

/**
 * The proxy, up: `{ port, refused, close }`.
 *   port    where it listens, at 127.0.0.1
 *   passes  [{ name, port }]: `name` and every name under it, at `port`, is a tunnel to that port of this machine
 * `refused`: one line for everything it was asked and did not pass.
 */
export const startConnectProxy = async ({ port, passes }) => {
    const refused = [];
    const sockets = new Set();
    const mine = (name, at) => passes.some((one) => one.port === at && (name === one.name || name.endsWith(`.${one.name}`)));
    const server = net.createServer((client) => {
        sockets.add(client);
        client.on("close", () => sockets.delete(client));
        client.on("error", () => undefined);
        client.once("data", (first) => {
            const line = first.toString("latin1").split("\r\n")[0];
            const [, name, at] = /^CONNECT ([a-z0-9.-]+):(\d+) HTTP\/1\.[01]$/.exec(line) ?? [];
            if (!name || !mine(name, Number(at))) {
                refused.push(line.slice(0, 160));
                return void client.destroy();
            }
            const there = net.connect(Number(at), "127.0.0.1", () => {
                client.write("HTTP/1.1 200 Connection Established\r\n\r\n");
                client.once("data", (hello) => {
                    if (hello[0] !== HANDSHAKE) {
                        refused.push(`${line.slice(0, 120)}: what followed was no TLS handshake`);
                        client.destroy();
                        return void there.destroy();
                    }
                    there.write(hello);
                    client.pipe(there);
                    there.pipe(client);
                });
            });
            sockets.add(there);
            there.on("close", () => (sockets.delete(there), client.destroy()));
            there.on("error", () => client.destroy());
            client.on("close", () => there.destroy());
        });
    });
    await listening(server, port).catch((e) => {
        throw new Error(`the walk's proxy could not listen on 127.0.0.1:${port} (${e.message}): is the port taken?`);
    });
    return {
        port,
        refused,
        close: () =>
            new Promise((done) => {
                server.close(() => done());
                for (const socket of sockets) socket.destroy();
            }),
    };
};
