// Bootstrap the account allowed to approve releases. Run only on a trusted,
// synchronized node. A deployment proof does not authenticate these queries.
// Neither the hosted server nor a page gets to supply the initial owner key.
import { createHash, createPublicKey } from "node:crypto";
import { stat, writeFile } from "node:fs/promises";
import { request } from "node:http";

const [socketPath, authority, account, destination] = process.argv.slice(2);

function check(ok, message) {
  if (!ok) throw Error(message);
}

function validateInput() {
  check(process.argv.length === 6 && destination && socketPath.startsWith("/"),
    "Usage: node owner.mjs /trusted/node.sock DOMAIN[:PORT] ACCOUNT OUTPUT.json");
  // Some Unix socket implementations silently truncate a long path.
  check(Buffer.byteLength(socketPath) <= (process.platform === "darwin" ? 103 : 107),
    "Trusted node socket path is too long");
  const host = authority.split(":")[0];
  check(host.length <= 242 && host.includes(".") && /[a-z]/.test(host.split(".").at(-1))
    && host.split(".").every(s => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(s))
    && !host.startsWith("home.") && host !== "pside.test" && !host.endsWith(".pside.test")
    && /^[a-z0-9.-]+(?::[1-9][0-9]{0,4})?$/.test(authority)
    && new URL("https://" + authority).host === authority,
    "Use the canonical network domain and non-default port, without the Home prefix");
  check(/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(account) && account.length <= 24,
    "Enter the canonical base account name");
  return host;
}

async function query(host, service, fields) {
  const response = await new Promise((resolve, reject) => {
    const req = request({
      socketPath, agent: false, method: "POST", path: "/graphql",
      headers: { host: service + "." + host, "Content-Type": "application/graphql" },
      signal: AbortSignal.timeout(8000),
    }, resolve);
    req.on("error", reject);
    req.end("{" + fields + "}");
  });
  const parts = [];
  let size = 0;
  for await (const part of response) {
    check((size += part.length) <= 65536, "Oversized reply from " + service);
    parts.push(part);
  }
  check(response.statusCode === 200, "Failed to read " + service);
  // Account sequences are uint64. Preserve the spelling of JSON numbers
  // before any lossy conversion to doubles on current Node releases.
  const reply = JSON.parse(Buffer.concat(parts).toString("utf8"), (field, value, context) =>
    field === "seq" && typeof value === "number"
      ? context?.source ?? (Number.isSafeInteger(value) ? String(value) : null)
      : value);
  check(reply?.data && !reply.errors, "Missing or invalid response from " + service);
  return reply.data;
}

function publicKey({ key, verifier }, owner = false) {
  check(typeof key === "string", "Missing public key");
  let der;
  if (/^(?:[0-9a-fA-F]{2})+$/.test(key)) {
    der = Buffer.from(key, "hex");
  } else {
    const pem = /^-----BEGIN PUBLIC KEY-----\r?\n([A-Za-z0-9+/=\r\n]+)-----END PUBLIC KEY-----\r?\n?$/.exec(key);
    check(pem, "Expected a public key in PEM or hex DER");
    const body = pem[1].replace(/[\r\n]/g, "");
    der = Buffer.from(body, "base64");
    check(der.toString("base64") === body, "Invalid public key encoding");
  }
  const parsed = createPublicKey({ key: der, format: "der", type: "spki" });
  const curve = parsed.asymmetricKeyDetails?.namedCurve;
  const valid = (verifier === "verify-k1" && curve === "secp256k1")
    || (verifier === "verify-r1" && curve === "prime256v1")
    || (!owner && verifier === "verify-br1" && curve === "prime256v1")
    || (!owner && verifier === "verify-384" && curve === "secp384r1");
  check(valid && parsed.asymmetricKeyType === "ec", "Unsupported account key or verifier");
  // Preserve the account's exact SPKI for the claim, but compare decoded
  // points so a compressed copy of the same key cannot count as distinct.
  const { crv, x, y } = parsed.export({ format: "jwk" });
  const n = Buffer.from(x, "base64url").length;
  const prefix = curve === "prime256v1" ? 26 : 23;
  const point = der.subarray(prefix);
  check(parsed.export({ format: "der", type: "spki" }).equals(der)
    && ((point.length === n + 1 && (point[0] === 2 || point[0] === 3))
      || (point.length === 2 * n + 1 && point[0] === 4)),
    "Expected a canonical compressed or uncompressed account key");
  return { der, id: [crv, x, y].join(".") };
}

async function readOwner(host) {
  const name = JSON.stringify(account);
  const { getAccount } = await query(host, "accounts",
    "getAccount(accountName:" + name + "){accountNum authService}");
  check(getAccount?.accountNum === account && getAccount.authService === "auth-sig",
    "The account must exist and use auth-sig");
  const { account: row } = await query(host, "auth-sig",
    "account(name:" + name + "){account state owner{key verifier seq} active{key verifier} priorOwners{key verifier}}");
  check(row?.account === account && row.state === "normal" && row.owner && row.active
    && Array.isArray(row.priorOwners), "Expected a normal auth-sig account");
  const { seq, verifier } = row.owner;
  check(typeof seq === "string" && /^(0|[1-9][0-9]{0,19})$/.test(seq)
    && BigInt(seq) <= 0xffffffffffffffffn, "Invalid owner key sequence");
  const owner = publicKey(row.owner, true);
  const active = publicKey(row.active);
  check(owner.id !== active.id, "Owner and active keys must be distinct");
  check(!row.priorOwners.some(prior => publicKey(prior).id === active.id),
    "An earlier owner key is now the active key");
  return { verifier, seq, spki: owner.der.toString("hex"), active: active.id };
}

async function main() {
  const host = validateInput();
  const socket = await stat(socketPath);
  check(socket.isSocket(), "Expected a trusted local Unix socket");
  const identity = async () => {
    const { identity: row } = await query(host, "merkle", "identity{chain head irreversible}");
    check(typeof row?.chain === "string" && /^[a-f0-9]{64}$/.test(row.chain)
      && Number.isSafeInteger(row.head) && Number.isSafeInteger(row.irreversible)
      && row.head >= row.irreversible && row.irreversible > 0, "Invalid chain identity");
    return row;
  };
  const first = await identity();
  const owner = await readOwner(host);
  const again = await readOwner(host);
  const last = await identity();
  const after = await stat(socketPath);
  check(after.dev === socket.dev && after.ino === socket.ino && last.chain === first.chain
    && last.head >= first.head && last.irreversible >= first.irreversible,
    "Trusted node or chain changed during enrollment");
  check(owner.spki === again.spki && owner.verifier === again.verifier
    && owner.seq === again.seq && owner.active === again.active,
    "Account keys changed during enrollment");
  const { verifier, seq, spki } = owner;
  const profile = { format: 1, authority, chain: last.chain, account, verifier, seq, spki };
  await writeFile(destination, JSON.stringify(profile, null, 2) + "\n", { flag: "wx", mode: 0o600 });
  console.log("Enrolled", account, "on", authority, "with owner sequence", seq);
  console.log("Owner SPKI SHA-256", createHash("sha256").update(Buffer.from(spki, "hex")).digest("hex"));
}

main().catch(error => {
  console.error("Owner enrollment failed.", error.message);
  process.exitCode = 1;
});
