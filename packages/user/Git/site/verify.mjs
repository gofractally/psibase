// Verify the standard SSHSIG envelope using the browser's P-256 implementation.
// A valid signature proves possession, not the identity in a commit's email.
import { base64, unbase64 } from "./git-exchange.mjs";
const ascii = (s) => new TextEncoder().encode(s);
const text = new TextDecoder("utf-8", { fatal: true });
const invalid = () => {
  throw Error("Malformed Git SSH signature.");
};
function reader(bytes) {
  let at = 0;
  const take = (n) => {
    if (at + n > bytes.length) invalid();
    const part = bytes.slice(at, at + n);
    at += n;
    return part;
  };
  const u32 = () => new DataView(take(4).buffer).getUint32(0);
  const field = () => take(u32());
  return {
    take,
    field,
    u32,
    string: () => text.decode(field()),
    end: () => {
      if (at !== bytes.length) invalid();
    },
  };
}
function field(bytes) {
  const out = new Uint8Array(4 + bytes.length);
  new DataView(out.buffer).setUint32(0, bytes.length);
  out.set(bytes, 4);
  return out;
}
function coordinate(bytes) {
  if (
    !bytes.length ||
    bytes.length > 33 ||
    bytes[0] >= 128 ||
    (!bytes[0] && bytes[1] < 128)
  )
    invalid();
  if (bytes.length === 33) bytes = bytes.slice(1);
  const out = new Uint8Array(32);
  out.set(bytes, 32 - bytes.length);
  return out;
}
export async function verifyCommit(bytes) {
  const end = bytes.findIndex((v, i) => v === 10 && bytes[i + 1] === 10);
  if (end < 0) invalid();
  const header = text.decode(bytes.subarray(0, end));
  const lines = header.split("\n");
  const begin = lines.findIndex((line) => line.startsWith("gpgsig "));
  if (begin < 0) return { status: "Unsigned" };
  if (lines[begin] !== "gpgsig -----BEGIN SSH SIGNATURE-----")
    return { status: "Other signature format" };
  let after = begin + 1;
  while (lines[after]?.startsWith(" ")) after++;
  if (
    lines[after - 1] !== " -----END SSH SIGNATURE-----" ||
    lines.slice(after).some((line) => line.startsWith("gpgsig "))
  )
    invalid();
  const raw = reader(
    unbase64(
      lines
        .slice(begin + 1, after - 1)
        .map((s) => s.slice(1))
        .join(""),
    ),
  );
  if (text.decode(raw.take(6)) !== "SSHSIG" || raw.u32() !== 1) invalid();
  const wire = raw.field(),
    pub = reader(wire);
  if (pub.string() !== "ecdsa-sha2-nistp256")
    return { status: "Other SSH key type" };
  if (pub.string() !== "nistp256") invalid();
  const point = pub.field();
  pub.end();
  const ns = raw.string(),
    reserved = raw.field(),
    hash = raw.string(),
    sig = reader(raw.field());
  raw.end();
  if (
    ns !== "git" ||
    reserved.length ||
    !["sha256", "sha512"].includes(hash) ||
    sig.string() !== "ecdsa-sha2-nistp256"
  )
    invalid();
  const inner = reader(sig.field());
  sig.end();
  const signature = new Uint8Array([
    ...coordinate(inner.field()),
    ...coordinate(inner.field()),
  ]);
  inner.end();
  lines.splice(begin, after - begin);
  const head = ascii(lines.join("\n"));
  const unsigned = new Uint8Array(head.length + bytes.length - end);
  unsigned.set(head);
  unsigned.set(bytes.subarray(end), head.length);
  const digest = new Uint8Array(
    await crypto.subtle.digest(
      hash === "sha512" ? "SHA-512" : "SHA-256",
      unsigned,
    ),
  );
  const data = Uint8Array.from([
    ...ascii("SSHSIG"),
    ...field(ascii(ns)),
    ...field(reserved),
    ...field(ascii(hash)),
    ...field(digest),
  ]);
  const key = await crypto.subtle.importKey(
    "raw",
    point,
    { name: "ECDSA", namedCurve: "P-256" },
    false,
    ["verify"],
  );
  const ok = await crypto.subtle.verify(
    { name: "ECDSA", hash: "SHA-256" },
    key,
    signature,
    data,
  );
  if (!ok) throw Error("Invalid Git signature.");
  const fp = base64(
    new Uint8Array(await crypto.subtle.digest("SHA-256", wire)),
  ).replace(/=+$/, "");
  return {
    status: "Valid SSH signature",
    fingerprint: "SHA256:" + fp,
    key: "ecdsa-sha2-nistp256 " + base64(wire),
  };
}
