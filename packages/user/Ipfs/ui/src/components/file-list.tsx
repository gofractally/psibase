import { ChevronRight, File as FileIcon, Folder, MoreHorizontal } from "lucide-react";
import { type DragEvent, type KeyboardEvent, useState } from "react";

import type { Entry } from "@/lib/plugin";

import { ROW, fromOutside } from "@/lib/drop";
import { join, kindOf, num, sizeOf } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@shared/shadcn/ui/dropdown-menu";

export type RowAction =
    | "download"
    | "rename"
    | "move"
    | "copy"
    | "link"
    | "content"
    | "unpin";

const LABELS: Record<RowAction, string> = {
    download: "Download",
    rename: "Rename",
    move: "Move to…",
    copy: "Make a copy",
    link: "Copy link",
    content: "Copy link by content",
    unpin: "Unpin",
};

/**
 * A row's menu. Your own: Download · Rename · Move to… · Make a copy ·
 * Copy link · Copy link by content · Unpin. Somebody else's: Download ·
 * Copy link · Copy link by content. (A folder is not downloaded: it is
 * opened.)
 */
export const menuOf = (entry: Pick<Entry, "kind">, mine: boolean): RowAction[] =>
    (mine
        ? (["download", "rename", "move", "copy", "link", "content", "unpin"] as RowAction[])
        : (["download", "link", "content"] as RowAction[])
    ).filter((action) => action !== "download" || entry.kind === "file");

export const labelOf = (action: RowAction) => LABELS[action];

export type RowNote = { text: string; bad?: boolean };

export interface FileListProps {
    path: string;
    mine: boolean;
    entries: Entry[];
    /** What is said under a row: why something failed, or how far a download is. */
    notes?: Record<string, RowNote>;
    /** The row whose name is being edited. */
    renaming?: string | null;
    /** A row for a new folder's name is shown first. */
    creating?: boolean;
    onOpen?: (entry: Entry) => void;
    onAction?: (action: RowAction, entry: Entry) => void;
    /** A name was given: `from` is the row renamed; null: the new folder. */
    onName?: (from: string | null, name: string) => void;
    onNameCancel?: () => void;
    /** A row of the list was dropped on a folder: its path, and the folder's. */
    onMoveRow?: (from: string, folder: string) => void;
    /** Files from outside were dropped on a folder (null: on the list). */
    onDropFiles?: (data: DataTransfer, folder: string | null) => void;
}

const NameField = ({
    label,
    initial,
    onDone,
    onCancel,
}: {
    label: string;
    initial: string;
    onDone: (name: string) => void;
    onCancel: () => void;
}) => {
    const [value, setValue] = useState(initial);
    const key = (event: KeyboardEvent<HTMLInputElement>) => {
        event.stopPropagation();
        if (event.key === "Enter") onDone(value.trim());
        if (event.key === "Escape") onCancel();
    };
    return (
        <input
            autoFocus
            aria-label={label}
            data-testid="name-field"
            className="border-input bg-background w-full max-w-sm rounded-md border px-2 py-1 text-sm"
            value={value}
            onChange={(event) => setValue(event.target.value)}
            onKeyDown={key}
            onBlur={onCancel}
            onFocus={(event) => {
                // The name without its ending, as a file manager selects it.
                const dot = initial.lastIndexOf(".");
                event.target.setSelectionRange(0, dot > 0 ? dot : initial.length);
            }}
        />
    );
};

/** The list of the open folder: Name, Size, Type, and each row's menu. */
export const FileList = ({
    path,
    mine,
    entries,
    notes = {},
    renaming,
    creating,
    onOpen,
    onAction,
    onName,
    onNameCancel,
    onMoveRow,
    onDropFiles,
}: FileListProps) => {
    const [over, setOver] = useState<string | null>(null);

    const accepts = (event: DragEvent) =>
        mine &&
        (fromOutside(event.dataTransfer) ||
            Array.from(event.dataTransfer.types).includes(ROW));
    const overFolder = (name: string) => (event: DragEvent) => {
        if (!accepts(event)) return;
        event.preventDefault();
        event.stopPropagation();
        setOver(name);
    };
    const dropOnFolder = (name: string) => (event: DragEvent) => {
        if (!accepts(event)) return;
        event.preventDefault();
        event.stopPropagation();
        setOver(null);
        const row = event.dataTransfer.getData(ROW);
        if (row) {
            if (row !== join(path, name)) onMoveRow?.(row, join(path, name));
        } else onDropFiles?.(event.dataTransfer, join(path, name));
    };

    const key = (entry: Entry) => (event: KeyboardEvent) => {
        if (event.target !== event.currentTarget) return;
        if (event.key === "Enter") onOpen?.(entry);
        if (mine && event.key === "F2") onAction?.("rename", entry);
        if (mine && (event.key === "Delete" || event.key === "Backspace"))
            onAction?.("unpin", entry);
    };

    return (
        <table className="w-full text-sm" data-testid="file-list" aria-label="Files in this folder">
            <thead>
                <tr className="text-muted-foreground border-b text-left text-xs">
                    <th scope="col" className="px-4 py-2 font-medium">Name</th>
                    <th scope="col" className="w-24 px-2 py-2 font-medium">Size</th>
                    <th scope="col" className="hidden w-32 px-2 py-2 font-medium sm:table-cell">Type</th>
                    <th scope="col" className="w-10 px-2 py-2">
                        <span className="sr-only">Actions</span>
                    </th>
                </tr>
            </thead>
            <tbody>
                {creating && (
                    <tr className="border-b" data-testid="new-folder-row">
                        <td className="px-4 py-1.5" colSpan={4}>
                            <span className="flex items-center gap-2">
                                <Folder className="text-muted-foreground size-4 shrink-0" aria-hidden />
                                <NameField
                                    label="Name of the new folder"
                                    initial="New folder"
                                    onDone={(name) => onName?.(null, name)}
                                    onCancel={() => onNameCancel?.()}
                                />
                            </span>
                            {notes[""] && (
                                <p role="alert" className="text-destructive mt-1 pl-6 text-xs">
                                    {notes[""].text}
                                </p>
                            )}
                        </td>
                    </tr>
                )}
                {entries.map((entry) => {
                    const folder = entry.kind === "folder";
                    const note = notes[entry.name];
                    const menu = menuOf(entry, mine);
                    return (
                        <tr
                            key={entry.name}
                            tabIndex={0}
                            data-testid="file-row"
                            data-name={entry.name}
                            data-kind={entry.kind}
                            draggable={mine && renaming !== entry.name}
                            onDragStart={(event) => {
                                event.dataTransfer.setData(ROW, join(path, entry.name));
                                event.dataTransfer.effectAllowed = "move";
                            }}
                            onDragOver={folder ? overFolder(entry.name) : undefined}
                            onDragLeave={folder ? () => setOver(null) : undefined}
                            onDrop={folder ? dropOnFolder(entry.name) : undefined}
                            onKeyDown={key(entry)}
                            onDoubleClick={() => onOpen?.(entry)}
                            className={cn(
                                "hover:bg-muted/50 focus-visible:bg-muted/60 border-b outline-none",
                                over === entry.name && "bg-primary/10 ring-primary ring-1",
                            )}
                        >
                            <td className="px-4 py-2">
                                <span className="flex min-w-0 items-center gap-2">
                                    {folder ? (
                                        <ChevronRight className="text-muted-foreground size-4 shrink-0" aria-hidden />
                                    ) : (
                                        <FileIcon className="text-muted-foreground size-4 shrink-0" aria-hidden />
                                    )}
                                    {renaming === entry.name ? (
                                        <NameField
                                            label={`New name for ${entry.name}`}
                                            initial={entry.name}
                                            onDone={(name) => onName?.(entry.name, name)}
                                            onCancel={() => onNameCancel?.()}
                                        />
                                    ) : folder ? (
                                        <button
                                            type="button"
                                            className="truncate text-left font-medium hover:underline"
                                            onClick={() => onOpen?.(entry)}
                                        >
                                            {entry.name}
                                        </button>
                                    ) : (
                                        <span className="truncate">{entry.name}</span>
                                    )}
                                </span>
                                {note && (
                                    <p
                                        role={note.bad ? "alert" : "status"}
                                        data-testid="row-note"
                                        className={cn(
                                            "mt-1 pl-6 text-xs",
                                            note.bad ? "text-destructive" : "text-muted-foreground",
                                        )}
                                    >
                                        {note.text}
                                    </p>
                                )}
                            </td>
                            <td className="text-muted-foreground px-2 py-2 tabular-nums">
                                {folder ? (
                                    "folder"
                                ) : entry.encoding === "br" ? (
                                    // The store knows a compressed file's stored size, not the other.
                                    <span data-testid="stored-size" title="Stored compressed. This is its stored size; the file itself is larger.">
                                        {sizeOf(num(entry.size))} stored
                                    </span>
                                ) : (
                                    sizeOf(num(entry.size))
                                )}
                            </td>
                            <td className="text-muted-foreground hidden px-2 py-2 sm:table-cell">
                                {folder ? "" : kindOf(entry)}
                            </td>
                            <td className="px-2 py-2 text-right">
                                {menu.length > 0 && (
                                    <DropdownMenu>
                                        <DropdownMenuTrigger asChild>
                                            <button
                                                type="button"
                                                aria-label={`Actions for ${entry.name}`}
                                                data-testid="row-menu"
                                                className="hover:bg-muted focus-visible:ring-ring/50 rounded-md p-1 outline-none focus-visible:ring-2"
                                            >
                                                <MoreHorizontal className="size-4" aria-hidden />
                                            </button>
                                        </DropdownMenuTrigger>
                                        <DropdownMenuContent align="end">
                                            {menu.map((action) => (
                                                <span key={action}>
                                                    {action === "unpin" && <DropdownMenuSeparator />}
                                                    <DropdownMenuItem
                                                        data-action={action}
                                                        onSelect={() => onAction?.(action, entry)}
                                                    >
                                                        {labelOf(action)}
                                                    </DropdownMenuItem>
                                                </span>
                                            ))}
                                        </DropdownMenuContent>
                                    </DropdownMenu>
                                )}
                            </td>
                        </tr>
                    );
                })}
            </tbody>
        </table>
    );
};
