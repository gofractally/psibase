import { ChevronDown, ChevronRight } from "lucide-react";
import { type DragEvent, useState } from "react";

import type { Tree } from "@/hooks/use-files";
import { ROW, fromOutside } from "@/lib/drop";
import { join, within } from "@/lib/words";

import { cn } from "@shared/lib/utils";

export interface FolderTreeProps {
    account: string;
    mine: boolean;
    tree: Tree;
    /** The open folder. */
    path: string;
    onGo?: (path: string) => void;
    onMoveRow?: (from: string, folder: string) => void;
    onDropFiles?: (data: DataTransfer, folder: string) => void;
}

/** What the top folder is called: "Your files", "bob's files". */
export const topName = (account: string, mine: boolean) =>
    mine ? "Your files" : `${account}'s files`;

/**
 * The folders: the top, the folders on the way to the open one, and what
 * was listed of each. A folder's own folders are known once it was opened.
 */
export const FolderTree = ({ account, mine, tree, path, onGo, onMoveRow, onDropFiles }: FolderTreeProps) => {
    const [over, setOver] = useState<string | null>(null);

    const accepts = (event: DragEvent) =>
        mine &&
        (fromOutside(event.dataTransfer) || Array.from(event.dataTransfer.types).includes(ROW));
    const targets = (folder: string) => ({
        onDragOver: (event: DragEvent) => {
            if (!accepts(event)) return;
            event.preventDefault();
            event.stopPropagation();
            setOver(folder);
        },
        onDragLeave: () => setOver(null),
        onDrop: (event: DragEvent) => {
            if (!accepts(event)) return;
            event.preventDefault();
            event.stopPropagation();
            setOver(null);
            const row = event.dataTransfer.getData(ROW);
            if (row) {
                if (!within(folder, row)) onMoveRow?.(row, folder);
            } else onDropFiles?.(event.dataTransfer, folder);
        },
    });

    const node = (folder: string, label: string, depth: number) => {
        const inner = tree[folder];
        const open = !!inner && within(path, folder);
        return (
            <li key={folder} role="treeitem" aria-expanded={inner ? open : undefined} aria-selected={folder === path}>
                <button
                    type="button"
                    data-testid="tree-folder"
                    data-path={folder}
                    aria-current={folder === path ? "page" : undefined}
                    onClick={() => onGo?.(folder)}
                    {...targets(folder)}
                    style={{ paddingLeft: `${0.5 + depth * 0.9}rem` }}
                    className={cn(
                        "hover:bg-muted/60 focus-visible:ring-ring/50 flex w-full items-center gap-1 rounded-md py-1 pr-2 text-left text-sm outline-none focus-visible:ring-2",
                        folder === path && "bg-muted font-semibold",
                        over === folder && "bg-primary/10 ring-primary ring-1",
                    )}
                >
                    {open ? (
                        <ChevronDown className="text-muted-foreground size-3.5 shrink-0" aria-hidden />
                    ) : (
                        <ChevronRight className="text-muted-foreground size-3.5 shrink-0" aria-hidden />
                    )}
                    <span className="truncate">{label}</span>
                    {folder === "/site" && (
                        <span className="ml-1 flex shrink-0 items-center gap-1 text-xs font-normal text-emerald-600 dark:text-emerald-400">
                            <span aria-hidden className="size-1.5 rounded-full bg-current" />
                            live
                        </span>
                    )}
                </button>
                {open && inner.length > 0 && (
                    <ul role="group">{inner.map((name) => node(join(folder, name), name, depth + 1))}</ul>
                )}
            </li>
        );
    };

    return (
        <nav aria-label="Folders" data-testid="folder-tree">
            <h2 className="text-muted-foreground px-2 pb-1 text-xs font-semibold uppercase tracking-wider">
                Folders
            </h2>
            <ul role="tree">{node("/", topName(account, mine), 0)}</ul>
        </nav>
    );
};
