import type { Waiting } from "@/hooks/use-files";
import type { Upload } from "@/lib/plugin";

import { nameOf, num, sizeOf } from "@/lib/words";

import { Button } from "@shared/shadcn/ui/button";
import { Progress } from "@shared/shadcn/ui/progress";

export type StripRow = {
    upload: Upload;
    /** What it is called: its name in the folder, or its place in a dropped folder. */
    name: string;
    /** The page has the file's bytes (it began the upload, or was given the file again). */
    held: boolean;
    error: string;
    busy: boolean;
};

export interface UploadsStripProps {
    rows: StripRow[];
    waiting: Waiting[];
    onContinue?: (row: StripRow) => void;
    onCancel?: (row: StripRow) => void;
    onHide?: (ids: string[]) => void;
    onRetry?: (tree: Waiting) => void;
}

/** How far an upload is, in words. */
export const progressOf = (upload: Upload): string =>
    upload.state === "done"
        ? upload.encoding === "br"
            ? `Done, ${sizeOf(num(upload.size))}, stored compressed as ${sizeOf(num(upload.stored_size))}`
            : `Done, ${sizeOf(num(upload.size))}`
        : upload.state === "hashing" || upload.state === "ready"
          ? "Not started"
          : `${sizeOf(num(upload.stored))} of ${sizeOf(num(upload.stored_size))}`;

/** The uploads strip: each upload with its bar, Continue after a failure, Cancel. */
export const UploadsStrip = ({ rows, waiting, onContinue, onCancel, onHide, onRetry }: UploadsStripProps) => {
    if (rows.length === 0 && waiting.length === 0) return null;
    const going = rows.filter((row) => row.upload.state !== "done");
    const done = rows.filter((row) => row.upload.state === "done");
    return (
        <section
            aria-label="Uploads"
            data-testid="uploads-strip"
            className="bg-card border-t px-4 py-3 text-sm"
        >
            <div className="mb-2 flex items-center justify-between">
                <h2 className="font-semibold" aria-live="polite">
                    {going.length > 0
                        ? `Uploading ${going.length === 1 ? "1 file" : `${going.length} files`}`
                        : waiting.length > 0
                          ? "Putting the folder in place"
                          : `Uploaded ${done.length === 1 ? "1 file" : `${done.length} files`}`}
                </h2>
                {done.length > 0 && (
                    <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => onHide?.(done.map((row) => row.upload.id))}
                    >
                        Hide finished
                    </Button>
                )}
            </div>
            <ul className="max-h-48 space-y-1.5 overflow-y-auto">
                {rows.map((row) => {
                    const { upload } = row;
                    const stuck = upload.state !== "done" && !row.busy;
                    const name = nameOf(row.name) ? row.name.replace(/^\//, "") : "a file of a folder";
                    return (
                        <li
                            key={upload.id}
                            data-testid="upload-row"
                            data-state={upload.state}
                            data-name={name}
                            className="flex flex-wrap items-center gap-x-3 gap-y-1"
                        >
                            <span className="w-48 min-w-0 truncate" title={name}>{name}</span>
                            {row.error ? (
                                <span role="alert" className="text-destructive min-w-0 flex-1">
                                    Could not finish: {row.error}
                                </span>
                            ) : (
                                <>
                                    <Progress
                                        className="max-w-xs flex-1"
                                        aria-label={`Upload of ${name}`}
                                        value={
                                            upload.state === "done"
                                                ? 100
                                                : num(upload.stored_size) > 0
                                                  ? (100 * num(upload.stored)) / num(upload.stored_size)
                                                  : 0
                                        }
                                    />
                                    <span className="text-muted-foreground min-w-0 flex-1 tabular-nums">
                                        {!row.held && upload.state !== "done"
                                            ? "Not finished. Choose the file again to continue."
                                            : progressOf(upload)}
                                    </span>
                                </>
                            )}
                            {upload.state !== "done" && (
                                <span className="flex gap-2">
                                    {stuck && (row.error || !row.held) && upload.state !== "hashing" && (
                                        <Button size="sm" variant="outline" onClick={() => onContinue?.(row)}>
                                            Continue
                                        </Button>
                                    )}
                                    <Button
                                        size="sm"
                                        variant="ghost"
                                        aria-label={`Cancel the upload of ${name}`}
                                        onClick={() => onCancel?.(row)}
                                    >
                                        Cancel
                                    </Button>
                                </span>
                            )}
                        </li>
                    );
                })}
                {waiting.map((tree) => (
                    <li key={tree.key} data-testid="upload-tree" className="flex flex-wrap items-center gap-x-3">
                        <span className="w-48 min-w-0 truncate">{tree.name}</span>
                        {tree.error ? (
                            <>
                                <span role="alert" className="text-destructive min-w-0 flex-1">
                                    The folder could not be put in place: {tree.error}
                                </span>
                                <Button size="sm" variant="outline" onClick={() => onRetry?.(tree)}>
                                    Continue
                                </Button>
                            </>
                        ) : (
                            <span className="text-muted-foreground min-w-0 flex-1">
                                {tree.busy
                                    ? "Putting the folder in place…"
                                    : "The folder appears when all its files are stored."}
                            </span>
                        )}
                    </li>
                ))}
            </ul>
        </section>
    );
};
