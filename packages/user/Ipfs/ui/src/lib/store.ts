// The provider's file store (the node-local service x-ipfs), where bytes
// live. The chain says what is held; the store takes the bytes of what is
// held, whoever sends them, because they are checked against the content
// id. So nothing here carries a session or a key.
import { siblingUrl } from "@psibase/common-lib";

import { type FileId, PART_SIZE } from "./cid";

const store = (path: string) => siblingUrl(null, "x-ipfs", path);

/** The address a file under a directory can be opened at. */
export const pathUrl = (root: string, path: string[]) =>
    store(`/ipfs/${root}/${path.map(encodeURIComponent).join("/")}`) +
    `?filename=${encodeURIComponent(path[path.length - 1] ?? "")}`;

/** The address a file can be opened at by its own content id. */
export const fileUrl = (cid: string, name: string) =>
    store(`/ipfs/${cid}`) + `?filename=${encodeURIComponent(name)}`;

/** A file's bytes, by content id. */
export const fetchFile = async (cid: string): Promise<Blob> => {
    const res = await fetch(store(`/ipfs/${cid}`));
    if (!res.ok) throw new Error(`the node does not have ${cid}`);
    return res.blob();
};

const reason = async (res: Response) =>
    (await res.text().catch(() => "")) || `${res.status} ${res.statusText}`;

const blocks = new Map<string, Uint8Array>();

/** A node block by content id. Blocks never change, so each is fetched once. */
export const fetchBlock = async (cid: string): Promise<Uint8Array> => {
    const have = blocks.get(cid);
    if (have) return have;
    const res = await fetch(store(`/block/${cid}`));
    if (!res.ok) throw new Error(`the node does not have ${cid}`);
    const bytes = new Uint8Array(await res.arrayBuffer());
    blocks.set(cid, bytes);
    return bytes;
};

/** Stores one block (a directory, or a small file). */
export const putBlock = async (cid: string, bytes: Uint8Array | Blob) => {
    const res = await fetch(store(`/block/${cid}`), { method: "PUT", body: bytes as BodyInit });
    if (!res.ok) throw new Error(await reason(res));
    if (bytes instanceof Uint8Array) blocks.set(cid, bytes);
};

/**
 * Sends a file's bytes to the node, continuing where an earlier attempt
 * stopped. `progress` is told how many bytes the node has.
 */
export const upload = async (
    file: Blob,
    id: FileId,
    progress?: (sent: number) => void,
): Promise<void> => {
    if (!id.root) {
        await putBlock(id.cid, file);
        progress?.(file.size);
        return;
    }
    await putBlock(id.cid, id.root);
    const state = await fetch(store(`/file/${id.cid}`));
    if (!state.ok) throw new Error(await reason(state));
    const have = await state.text();
    if (have === "complete") {
        progress?.(file.size);
        return;
    }
    let next = Number(have);
    while (next < id.parts) {
        progress?.(next * PART_SIZE);
        const part = file.slice(next * PART_SIZE, (next + 1) * PART_SIZE);
        const res = await fetch(store(`/file/${id.cid}/${next}`), {
            method: "PUT",
            body: part,
        });
        if (res.status === 409) {
            next = Number(await res.text());
            continue;
        }
        if (!res.ok) throw new Error(await reason(res));
        ++next;
    }
    progress?.(file.size);
};

/** What the provider says about a job it was told of. */
export interface JobReport {
    chain: "waiting" | "complete" | "failed" | "cancelled" | "gone" | "unknown";
    applied: boolean;
    state: "unknown" | "running" | "posted" | "failed";
    status: string;
    detail: string;
    outputRoot: string;
    runMs: number;
    consoleSize: number;
    console: string;
}

/** Tells the provider a reserved job is waiting. False if the chain does not show it yet. */
export const takeUp = async (job: number): Promise<boolean> => {
    const res = await fetch(store(`/jobs/${job}`), { method: "POST" });
    if (res.ok) return true;
    if (res.status === 404 && (await res.clone().text()).includes("No such job")) return false;
    throw new Error(await reason(res));
};

export const jobReport = async (job: number): Promise<JobReport> => {
    const res = await fetch(store(`/jobs/${job}`));
    if (!res.ok) throw new Error(await reason(res));
    return (await res.json()) as JobReport;
};
