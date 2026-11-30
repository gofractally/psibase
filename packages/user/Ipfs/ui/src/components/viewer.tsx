import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { fetchFile, fileUrl } from "@/lib/store";
import { formatBytes } from "@/lib/units";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";
import { Textarea } from "@shared/shadcn/ui/textarea";

export interface Viewed {
    name: string;
    cid: string;
    /** Bytes of the file */
    bytes: number;
    /** Where it came from, to say so */
    from: string;
}

const TEXT =
    /\.(txt|md|c|cc|cpp|cxx|h|hpp|rs|toml|json|js|mjs|ts|tsx|jsx|py|sh|css|html|xml|yml|yaml|csv|log|wit|cmake|ini|cfg)$/i;
const IMAGE = /\.(png|jpe?g|gif|webp|avif|svg)$/i;
const VIDEO = /\.(mp4|webm|mov|m4v)$/i;
const AUDIO = /\.(mp3|wav|ogg|m4a)$/i;
/** The most text shown or edited in the page. */
const MOST_TEXT = 1024 * 1024;

export const kindOf = (name: string) =>
    TEXT.test(name) || !name.includes(".")
        ? "text"
        : IMAGE.test(name)
          ? "image"
          : VIDEO.test(name)
            ? "video"
            : AUDIO.test(name)
              ? "audio"
              : "other";

const download = async (file: Viewed) => {
    const url = URL.createObjectURL(await fetchFile(file.cid));
    const a = document.createElement("a");
    a.href = url;
    a.download = file.name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
};

/**
 * Shows a file: text (editable when `onSave` is given), an image, video or
 * sound; anything else is offered as a download.
 */
export const Viewer = ({
    file,
    onClose,
    onSave,
}: {
    file: Viewed | null;
    onClose: () => void;
    onSave?: (text: string) => Promise<void>;
}) => {
    const kind = file ? kindOf(file.name) : "other";
    const readable = !!file && kind === "text" && file.bytes <= MOST_TEXT;
    const { data: text, error } = useQuery({
        queryKey: ["text", file?.cid],
        queryFn: async () => (await fetchFile(file!.cid)).text(),
        enabled: readable,
        staleTime: Infinity,
    });
    const [draft, setDraft] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);
    useEffect(() => setDraft(null), [file?.cid]);

    if (!file) return null;
    const url = fileUrl(file.cid, file.name);
    const changed = draft !== null && draft !== text;
    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="flex max-h-[90vh] max-w-4xl flex-col">
                <DialogHeader>
                    <DialogTitle data-testid="viewer-title">{file.name}</DialogTitle>
                    <DialogDescription>
                        {formatBytes(file.bytes)} · {file.from}
                    </DialogDescription>
                </DialogHeader>
                <div className="min-h-0 flex-1 overflow-auto">
                    {kind === "image" ? (
                        <img src={url} alt={file.name} className="mx-auto max-h-[65vh]" />
                    ) : kind === "video" ? (
                        <video src={url} controls className="mx-auto max-h-[65vh] w-full" />
                    ) : kind === "audio" ? (
                        <audio src={url} controls className="w-full" />
                    ) : readable ? (
                        error ? (
                            <p className="text-destructive text-sm">{error.message}</p>
                        ) : text === undefined ? (
                            <p className="text-muted-foreground text-sm">Reading…</p>
                        ) : onSave ? (
                            <Textarea
                                data-testid="viewer-text"
                                className="h-[60vh] resize-none font-mono text-xs"
                                spellCheck={false}
                                value={draft ?? text}
                                onChange={(e) => setDraft(e.target.value)}
                            />
                        ) : (
                            <pre
                                data-testid="viewer-text"
                                className="whitespace-pre-wrap break-words font-mono text-xs"
                            >
                                {text}
                            </pre>
                        )
                    ) : (
                        <p className="text-muted-foreground text-sm">
                            {kind === "text"
                                ? "This file is too large to show here."
                                : "This kind of file is not shown here."}{" "}
                            Download it to open it.
                        </p>
                    )}
                </div>
                <div className="flex justify-end gap-2">
                    {onSave && readable ? (
                        <Button
                            disabled={!changed || saving}
                            onClick={async () => {
                                setSaving(true);
                                try {
                                    await onSave(draft!);
                                    onClose();
                                } finally {
                                    setSaving(false);
                                }
                            }}
                        >
                            {saving ? "Saving" : "Save"}
                        </Button>
                    ) : null}
                    <Button variant="secondary" onClick={() => void download(file)}>
                        Download
                    </Button>
                </div>
            </DialogContent>
        </Dialog>
    );
};
