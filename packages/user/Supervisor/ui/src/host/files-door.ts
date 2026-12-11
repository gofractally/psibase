// One file of an account's own files, fetched by this frame from the Files service's public door
// (`GET /@<account>/<path>` of `ipfs.<network>`, packages/user/Ipfs/query-service): for ./user-preferences.ts.
// A user's files are readable by anybody, so nothing of the session goes with the request.
import { siblingUrl } from "@psibase/common-lib/rpc";

/** The Files service's account (the design book's `files`; `ipfs` in this tree). */
const FILES = "ipfs";

/** The file's bytes as hex; null: there is none; undefined: not fetched (the node, or more than `most` bytes). */
export const filesDoor = async (account: string, path: string, most: number): Promise<string | null | undefined> => {
    try {
        const reply = await fetch(siblingUrl(null, FILES, `/@${account}${path}`), { credentials: "omit", cache: "no-store" });
        if (reply.status === 404) return null;
        if (!reply.ok) return undefined;
        const bytes = new Uint8Array(await reply.arrayBuffer());
        if (bytes.length > most) return undefined;
        return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    } catch {
        return undefined;
    }
};
