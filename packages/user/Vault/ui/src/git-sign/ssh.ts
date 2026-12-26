// The same key, policy and OpenSSH wire format as rust/psibase_vault/src/git.rs.
// No API signs arbitrary bytes, precomputed digests or app-selected namespaces.
import { p256 } from "@noble/curves/p256";
import { hmac } from "@noble/hashes/hmac";
import { sha256 } from "@noble/hashes/sha256";
import { sha512 } from "@noble/hashes/sha512";
import {
    hexToBytes,
    concatBytes as join,
    utf8ToBytes as utf8,
} from "@noble/hashes/utils";
import { base64 } from "@scure/base";

const algorithm = "ecdsa-sha2-nistp256";
const magic = utf8("SSHSIG");
const invalid = "Expected an unsigned UTF-8 Git commit or annotated tag.";
export interface GitReview {
    kind: "commit" | "tag";
    account: string;
    app: string;
    chain: string;
    expected: string;
    repository: string;
    payload: string;
}
const objectId = /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/;
const identity = /^[^<>]+ <[^<> ]+> [0-9]+ [+-][0-9]{4}$/;
function validTag(s: string) {
    return (
        !!s &&
        !s.startsWith("-") &&
        !s.endsWith(".") &&
        !s.includes("..") &&
        !s.includes("@{") &&
        !/[ ~^:?*[\\]/.test(s) &&
        s
            .split("/")
            .every(
                (part) =>
                    part && !part.startsWith(".") && !part.endsWith(".lock"),
            )
    );
}

/** Validate the exact bytes shown in the trusted sheet, and validate again in its worker. */
export function reviewPayload(r: GitReview) {
    if (
        typeof r.repository !== "string" ||
        !/^[a-zA-Z0-9._/-]{1,256}$/.test(r.repository) ||
        r.repository.split("/").some((p) => !p || p === "." || p === "..") ||
        typeof r.chain !== "string" ||
        !/^[a-f0-9]{64}$/.test(r.chain) ||
        typeof r.expected !== "string" ||
        !/^ecdsa-sha2-nistp256 [a-zA-Z0-9+/]{139}=$/.test(r.expected) ||
        typeof r.payload !== "string" ||
        r.payload.length > 2 * 1024 * 1024
    )
        throw new Error(invalid);
    const bytes = hexToBytes(r.payload);
    const text = new TextDecoder("utf-8", {
        fatal: true,
        ignoreBOM: true,
    }).decode(bytes);
    const cut = text.indexOf("\n\n");
    if (
        cut < 0 ||
        !text.endsWith("\n") ||
        text.slice(0, cut).includes("\t") ||
        /[\p{Cc}\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069\ufeff]/u.test(
            text.replace(/[\n\t]/g, ""),
        ) ||
        /^-----BEGIN .*SIGNATURE-----/m.test(text.slice(cut + 2))
    )
        throw new Error(invalid);
    const lines = text.slice(0, cut).split("\n");
    let index = 0;
    const read = (key: string) => {
        const line = lines[index++];
        if (!line?.startsWith(key + " ")) throw new Error(invalid);
        return line.slice(key.length + 1);
    };
    if (r.kind === "commit") {
        const tree = read("tree");
        if (!objectId.test(tree)) throw new Error(invalid);
        while (lines[index]?.startsWith("parent ")) {
            const p = read("parent");
            if (p.length !== tree.length || !objectId.test(p))
                throw new Error(invalid);
        }
        if (!identity.test(read("author")) || !identity.test(read("committer")))
            throw new Error(invalid);
    } else if (r.kind === "tag") {
        if (
            !objectId.test(read("object")) ||
            !["commit", "tag", "blob", "tree"].includes(read("type")) ||
            !validTag(read("tag")) ||
            !identity.test(read("tagger"))
        )
            throw new Error(invalid);
    } else throw new Error(invalid);
    if (index !== lines.length) throw new Error(invalid);
    return { bytes, text };
}

function u32(value: number) {
    const bytes = new Uint8Array(4);
    new DataView(bytes.buffer).setUint32(0, value);
    return bytes;
}
function field(bytes: Uint8Array) {
    return join(u32(bytes.length), bytes);
}
function mpint(bytes: Uint8Array) {
    const start = bytes.findIndex((n) => n !== 0);
    if (start < 0) return u32(0);
    const n = bytes.subarray(start);
    return field(n[0] >= 128 ? join(Uint8Array.of(0), n) : n);
}
function signingKey(p: Uint8Array, chain: Uint8Array, account: bigint) {
    if (
        p.length !== 32 ||
        chain.length !== 32 ||
        account <= 0n ||
        account >= 1n << 64n
    )
        throw new Error("Invalid Git key context.");
    const id = new Uint8Array(8);
    new DataView(id.buffer).setBigUint64(0, account, true);
    const scope = join(utf8("psibase/vault/git-ssh/p256/v1\0"), chain, id);
    for (let i = 0; i < 256; ++i) {
        const key = hmac(sha256, p, join(scope, Uint8Array.of(i)));
        if (p256.utils.isValidPrivateKey(key)) return key;
        key.fill(0);
    }
    throw new Error("Git key unavailable.");
}

/** No review object means return only the public key. Only the private worker passes a review. */
export function gitAnswer(
    p: Uint8Array,
    chain: Uint8Array,
    account: bigint,
    request?: GitReview,
) {
    const key = signingKey(p, chain, account);
    try {
        const name = field(utf8(algorithm));
        const pub = join(
            name,
            field(utf8("nistp256")),
            field(p256.getPublicKey(key, false)),
        );
        const label = algorithm + " " + base64.encode(pub);
        if (!request) return label;
        if (request.expected !== label) throw new Error("Git key mismatch.");
        const { bytes } = reviewPayload(request);
        const meta = join(field(utf8("git")), u32(0), field(utf8("sha512")));
        const digest = sha256(join(magic, meta, field(sha512(bytes))));
        const rs = p256
            .sign(digest, key, { prehash: false, lowS: true })
            .toCompactRawBytes();
        const sig = join(
            name,
            field(join(mpint(rs.subarray(0, 32)), mpint(rs.subarray(32)))),
        );
        const armor = base64.encode(
            join(magic, u32(1), field(pub), meta, field(sig)),
        );
        return (
            "-----BEGIN SSH SIGNATURE-----\n" +
            armor.match(/.{1,70}/g)!.join("\n") +
            "\n-----END SSH SIGNATURE-----\n"
        );
    } finally {
        key.fill(0);
    }
}
