// What was dropped on the page, or chosen in a file dialog, as a list of
// files each with its path in what was dropped: "a.txt" for a file,
// "site/css/a.css" for a file of a dropped folder.
import type { Picked } from "./files";

/** The mark of a row of the list being dragged (to a folder: a move). */
export const ROW = "application/x-psibase-files-row";

/** The parts of the browser's entries the page reads (FileSystemEntry). */
export interface DroppedEntry {
    isFile: boolean;
    isDirectory: boolean;
    name: string;
    file?: (ok: (file: File) => void, no: (error: unknown) => void) => void;
    createReader?: () => {
        readEntries: (
            ok: (entries: DroppedEntry[]) => void,
            no: (error: unknown) => void,
        ) => void;
    };
}

const walk = async (
    entry: DroppedEntry,
    above: string,
    out: Picked[],
): Promise<void> => {
    const name = above ? `${above}/${entry.name}` : entry.name;
    if (entry.isFile && entry.file) {
        const file = await new Promise<File>((ok, no) => entry.file!(ok, no));
        out.push({ file, name });
    } else if (entry.isDirectory && entry.createReader) {
        const reader = entry.createReader();
        // A reader gives a folder's entries some at a time, until none.
        for (;;) {
            const some = await new Promise<DroppedEntry[]>((ok, no) =>
                reader.readEntries(ok, no),
            );
            if (some.length === 0) break;
            for (const inner of some) await walk(inner, name, out);
        }
    }
};

/** Every file of what was dropped, folders read through. */
export const pickedOfEntries = async (
    entries: DroppedEntry[],
): Promise<Picked[]> => {
    const out: Picked[] = [];
    for (const entry of entries) await walk(entry, "", out);
    return out;
};

/** Files chosen in a file dialog; a folder's files carry their path in it. */
export const pickedOfFiles = (files: Iterable<File>): Picked[] =>
    Array.from(files, (file) => ({
        file,
        name: file.webkitRelativePath || file.name,
    }));

/** What a drop from outside the page holds. (Read at once: the list is void after the event.) */
export const pickedOfDrop = (data: DataTransfer): Promise<Picked[]> => {
    const entries: DroppedEntry[] = [];
    const loose: File[] = [];
    for (const item of Array.from(data.items ?? [])) {
        if (item.kind !== "file") continue;
        const entry = item.webkitGetAsEntry?.() as DroppedEntry | null;
        if (entry) entries.push(entry);
        else {
            const file = item.getAsFile();
            if (file) loose.push(file);
        }
    }
    if (entries.length === 0 && loose.length === 0)
        return Promise.resolve(pickedOfFiles(Array.from(data.files ?? [])));
    return pickedOfEntries(entries).then((picked) => [
        ...picked,
        ...pickedOfFiles(loose),
    ]);
};

/** Whether what is dragged over the page comes from outside it. */
export const fromOutside = (data: DataTransfer | null): boolean =>
    !!data && Array.from(data.types).includes("Files");
