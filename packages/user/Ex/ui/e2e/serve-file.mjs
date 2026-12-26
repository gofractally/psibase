// ONE FILE, SERVED OVER HTTPS ON LOOPBACK: what the mock walk (ex-mock.mjs) opens its browsers at.
//
//   node serve-file.mjs <file> <port>
//
// It listens at 127.0.0.1 only and answers `/` (and `/index.html`) with the file as it is on disk at that moment,
// never to be kept; anything else is 404. Once it listens it prints one line, "up <port>". It is stopped by ending
// its process (the mock walk does, by the pid it started).
//
// HTTPS ONLY: nothing is served in the clear. THE CERTIFICATE is made when it starts and lives in this process's
// memory: a key made here and a certificate it signs itself for 127.0.0.1, good for a day (openssl, which the node
// walks use too, is handed the key on its input and prints the certificate; no file is written). Nobody's trust
// store knows it: a browser must be told to take it (the mock walk's contexts are, `ignoreHTTPSErrors`), and it
// is for nothing but a walk's own browsers on the machine it runs on.
import { execFileSync } from "node:child_process";
import { generateKeyPairSync } from "node:crypto";
import fs from "node:fs";
import https from "node:https";

const [file, portText] = process.argv.slice(2);
const port = Number(portText);
if (!file || !fs.existsSync(file) || !Number.isInteger(port) || port < 1 || port > 65535) {
    console.error("serve-file: node serve-file.mjs <file> <port>   (a file that is there, and a port)");
    process.exit(2);
}
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".json": "application/json", ".svg": "image/svg+xml" };
const type = TYPES[file.slice(file.lastIndexOf("."))] ?? "application/octet-stream";

const key = generateKeyPairSync("ec", { namedCurve: "prime256v1" }).privateKey.export({ type: "pkcs8", format: "pem" });
let cert;
try {
    cert = execFileSync("openssl", ["req", "-x509", "-new", "-key", "/dev/stdin", "-subj", "/CN=127.0.0.1", "-days", "1"], { input: key, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
} catch (e) {
    console.error(`serve-file: openssl made no certificate: ${String(e?.stderr || e?.message).trim().slice(0, 300)}`);
    process.exit(2);
}

https
    .createServer({ key, cert }, (request, answer) => {
        const at = (request.url ?? "/").split("?")[0];
        if ((request.method !== "GET" && request.method !== "HEAD") || (at !== "/" && at !== "/index.html")) return void answer.writeHead(404).end();
        let body;
        try {
            body = fs.readFileSync(file);
        } catch {
            return void answer.writeHead(503, { "content-type": "text/plain" }).end("the file is not there");
        }
        answer.writeHead(200, { "content-type": type, "content-length": body.length, "cache-control": "no-store" }).end(request.method === "HEAD" ? undefined : body);
    })
    .on("error", (e) => {
        console.error(`serve-file: ${e.message}`);
        process.exit(1);
    })
    .listen(port, "127.0.0.1", () => console.log(`up ${port}`));
