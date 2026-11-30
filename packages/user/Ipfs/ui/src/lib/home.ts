// Changes to the account's home. Each is worked out as a new directory
// tree, recorded on chain as the new root, and only then are the new
// blocks sent to the node: the chain holding the root is what makes the
// node take what is under it.

import { getHome } from "@/hooks/use-home";

import { callPluginFunction, ipfs } from "@shared/lib/plugins";

import { idOfFile } from "./cid";
import { type Link, editDirectory, emptyDirectory, linkSizeOfFile } from "./dag";
import { fetchBlock, putBlock, upload } from "./store";

/** Applies `edit` to the entries of the folder at `path` in the home. */
export const changeFolder = async (
    account: string,
    path: string[],
    edit: (entries: Link[]) => Link[],
    extra: { cid: string; bytes: Uint8Array }[] = [],
) => {
    const now = await getHome(account);
    const next = await editDirectory(now.root, path, edit, fetchBlock);
    await callPluginFunction(ipfs.api.setHome, [next.root, BigInt(next.size)]);
    for (const block of [...next.blocks, ...extra]) await putBlock(block.cid, block.bytes);
    return next;
};

const replacing = (entries: Link[], added: Link[]) => [
    ...entries.filter((e) => !added.some((a) => a.name === e.name)),
    ...added,
];

/** Adds files to the folder at `path`, replacing any of the same name. */
export const addFiles = async (
    account: string,
    path: string[],
    files: File[],
    progress: (what: string, done: number, size: number) => void,
) => {
    const ids = [];
    for (const file of files) {
        if (file.size === 0) throw new Error(`${file.name} is empty`);
        const id = await idOfFile(file, (done) => progress(`Reading ${file.name}`, done, file.size));
        ids.push({ file, id });
    }
    progress("Recording the new folder on chain", 0, 1);
    await changeFolder(account, path, (entries) =>
        replacing(
            entries,
            ids.map(({ file, id }) => ({
                name: file.name,
                cid: id.cid,
                size: linkSizeOfFile(file.size, id.root),
            })),
        ),
    );
    for (const { file, id } of ids)
        await upload(file, id, (done) => progress(`Sending ${file.name}`, done, file.size));
};

/** Puts content the node already has (a job's output) into the home at `path`. */
export const saveToHome = async (
    account: string,
    files: { path: string[]; cid: string; size: number }[],
) => {
    // One folder at a time: each change starts from the home as it then is.
    for (const file of files) {
        const name = file.path[file.path.length - 1]!;
        await changeFolder(account, file.path.slice(0, -1), (entries) =>
            replacing(entries, [{ name, cid: file.cid, size: file.size }]),
        );
    }
};

export const removeEntry = (account: string, path: string[], name: string) =>
    changeFolder(account, path, (entries) => entries.filter((e) => e.name !== name));

export const newFolder = async (account: string, path: string[], name: string) => {
    if (!name || name === "." || name === ".." || name.includes("/"))
        throw new Error("that cannot be a folder's name");
    const empty = await emptyDirectory();
    await changeFolder(
        account,
        path,
        (entries) => {
            if (entries.some((e) => e.name === name)) throw new Error(`${name} is already there`);
            return [...entries, { ...empty.link, name }];
        },
        [{ cid: empty.link.cid, bytes: empty.bytes }],
    );
};
