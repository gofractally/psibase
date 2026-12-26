// Operator-only bootstrap. The Unix socket must belong to the independently
// trusted chain. Never replace it with an HTTP endpoint supplied by a site.
import { request } from "node:http";
import { writeFile, stat } from "node:fs/promises";
import { strict as assert } from "node:assert";
const [socketPath, authority, destination, ...services] = process.argv.slice(2);
assert(destination && socketPath.startsWith("/") && /^[a-z0-9.-]+(:[0-9]+)?$/.test(authority),
  "enroll.mjs /trusted/node.sock DOMAIN[:PORT] OUTPUT [additional-plugin ...]");
assert((await stat(socketPath)).isSocket(), "Expected trusted node socket");
const host = authority.split(":")[0];
function read(query) {
  return new Promise((resolve, reject) => {
    const req = request({
      socketPath, path: query ? "/graphql" : "/native/deployments",
      method: query ? "POST" : "GET",
      headers: { host: query ? "dyn-ld." + host : host, "content-type": "application/json" },
      signal: AbortSignal.timeout(8000),
    }, (res) => {
      const parts = [];
      let size = 0;
      res.on("data", (b) => {
        if ((size += b.length) > 1048576) res.destroy(Error("Response too large"));
        else parts.push(b);
      });
      res.on("error", reject).on("end", () => {
        try {
          assert.equal(res.statusCode, 200);
          resolve(JSON.parse(Buffer.concat(parts)));
        } catch (e) { reject(e); }
      });
    });
    req.on("error", reject);
    req.end(query ? JSON.stringify({query}) : undefined);
  });
}
const {chain, consensus, header, signature} = await read();
for (const value of [chain, consensus, header, signature])
  assert(typeof value === "string" && /^([0-9a-f]{2})+$/.test(value));
assert.equal(chain.length, 64);
assert.equal(signature.length, 128, "Expected signed verify-r1 header");
// Only legacy import aliases are policy. Proofs, content and dependencies of
// other sites are not scanned. Pin any extra legacy entry points explicitly.
const pending = new Set(["home", "supervisor", "vault", "common-api", ...services]);
const linkage = Object.create(null);
for (const name of pending) {
  assert(pending.size <= 1024 && /^[a-z][a-z0-9+-]{0,27}$/.test(name));
  const result = await read('{depsFor(service:' + JSON.stringify(name) + '){deps{name service}}}');
  assert(!result.errors && result.data && "depsFor" in result.data);
  linkage[name] = result.data.depsFor;
  for (const { service } of linkage[name]?.deps ?? []) pending.add(service);
}
const last = await read();
assert(last.chain === chain && last.consensus === consensus, "Consensus changed during enrollment");
const profile = JSON.stringify({ format: 2, authority, chain, consensus, header, signature, linkage });
assert(Buffer.byteLength(profile) <= 1048576);
await writeFile(destination, profile, {flag:"wx", mode:0o600});
console.log("Enrolled", authority, chain, pending.size, "legacy import maps,", Buffer.byteLength(profile), "bytes");
