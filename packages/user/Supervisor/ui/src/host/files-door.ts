// One file of an account's own files, fetched by this frame from the Files service (`ipfs.<network>`,
// packages/user/Ipfs/query-service): for ./user-preferences.ts. A user's files are readable by anybody.
// BY THE TWO DOORS THE FILES APP'S OWN CLIENT PLUGIN READS BY (Ipfs/client-plugin/src/node.rs `resolve`, `chunk`),
// which a page of another origin may read: the path is resolved to the file's content id, and the bytes are asked
// for by that id. (`GET /@<account>/<path>` is for a browser to show a file: it is answered sandboxed and without
// leave for another origin's script to read it.) ONLY A FILE THAT IS ONE BLOCK, stored as it is: a settings file is.
import { siblingUrl } from "@psibase/common-lib/rpc";

/** The Files service's account (the design book's `files`; `ipfs` in this tree). */
const FILES = "ipfs";
/** The content type of a request for one block's bytes (the Files query service's `CHUNK_REQUEST`). */
const CHUNK_REQUEST = "application/x-ipfs-chunk";
/** A content id of ONE raw block (CIDv1, base32, raw, sha2-256): the whole file is that block. */
const ONE_BLOCK = /^bafkrei[a-z2-7]{52}$/;

/**
 * The file's bytes as hex; null: there is none; undefined: not fetched (the node, a file of more than one block or
 * more than `most` bytes). `token`: the signed-in user's, where the node asks who reads (a gated node); nothing else
 * of the session goes with the request.
 */
export const filesDoor = async (account: string, path: string, most: number, token?: string): Promise<string | null | undefined> => {
    try {
        const who = token ? { Authorization: `Bearer ${token}` } : undefined;
        const door = siblingUrl(null, FILES, "/graphql");
        const asked = await fetch(door, {
            method: "POST",
            credentials: "omit",
            cache: "no-store",
            headers: { "Content-Type": "application/graphql", ...who },
            body: `query { resolve(account: ${JSON.stringify(account)}, folder: "", path: ${JSON.stringify(path.replace(/^\//, ""))}) { kind handle encoding } }`,
        });
        if (!asked.ok) return undefined;
        const said = (await asked.json()) as { data?: { resolve?: { kind?: unknown; handle?: unknown; encoding?: unknown } | null } };
        if (!said.data) return undefined;
        const found = said.data.resolve;
        if (!found || found.kind !== "file") return null;
        if (typeof found.handle !== "string" || !ONE_BLOCK.test(found.handle) || found.encoding) return undefined;
        const reply = await fetch(door, { method: "POST", credentials: "omit", cache: "no-store", headers: { "Content-Type": CHUNK_REQUEST, ...who }, body: found.handle });
        if (reply.status === 404) return null;
        if (!reply.ok) return undefined;
        const bytes = new Uint8Array(await reply.arrayBuffer());
        if (bytes.length > most) return undefined;
        return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    } catch {
        return undefined;
    }
};
