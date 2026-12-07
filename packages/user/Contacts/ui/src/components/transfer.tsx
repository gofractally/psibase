// How the list moves to another device: saved as a file here, brought in
// there (../../MOCK.md, section 4).
import { useRef, useState } from "react";

import type { Imported } from "@/lib/plugin";

import { broughtIn } from "@/lib/words";
import { Button } from "@shared/shadcn/ui/button";
import { DialogFooter, DialogHeader, DialogTitle } from "@shared/shadcn/ui/dialog";

export const SaveList = ({
    onSave,
    onCancel,
}: {
    /** What went wrong, in the words it came with; null: saved. */
    onSave: () => Promise<string | null>;
    onCancel: () => void;
}) => {
    const [said, setSaid] = useState<string | null>(null);
    return (
        <div className="space-y-4 text-sm" data-testid="save-list">
            <DialogHeader>
                <DialogTitle>Save my contacts as a file</DialogTitle>
            </DialogHeader>
            <p>
                Your contacts are kept on this device only. To have them on another device, save them as a file here
                and bring the file in there.
            </p>
            <p>Anyone who has the file can read your contacts&apos; names and notes.</p>
            {said && <p role="alert" data-testid="said">{said}</p>}
            <DialogFooter>
                <Button type="button" variant="outline" onClick={onCancel}>Cancel</Button>
                <Button type="button" onClick={() => void onSave().then(setSaid)}>Save file</Button>
            </DialogFooter>
        </div>
    );
};

export const BringIn = ({
    onBringIn,
    onCancel,
}: {
    /** The plugin's sentence when the text is not a list; null: brought in. */
    onBringIn: (text: string, replace: boolean) => Promise<string | null>;
    onCancel: () => void;
}) => {
    const input = useRef<HTMLInputElement>(null);
    const [file, setFile] = useState<File | null>(null);
    const [replace, setReplace] = useState(false);
    const [said, setSaid] = useState<string | null>(null);
    return (
        <form
            className="space-y-4 text-sm"
            data-testid="bring-in-form"
            onSubmit={(event) => {
                event.preventDefault();
                if (!file) return;
                void file
                    .text()
                    .then((text) => onBringIn(text, replace))
                    .then(setSaid);
            }}
        >
            <DialogHeader>
                <DialogTitle>Bring in a saved list</DialogTitle>
            </DialogHeader>
            <p>Choose the file you saved from Contacts on another device.</p>
            <p className="flex items-center gap-3">
                <Button type="button" variant="outline" onClick={() => input.current?.click()}>Choose a file…</Button>
                <span data-testid="file-name">{file?.name}</span>
                <input
                    ref={input}
                    type="file"
                    hidden
                    data-testid="file-input"
                    aria-label="The file you saved from Contacts"
                    onChange={(event) => { setFile(event.target.files?.[0] ?? null); setSaid(null); }}
                />
            </p>
            <fieldset className="space-y-1.5">
                <legend className="mb-1.5">If a contact is already in your list:</legend>
                <label className="flex items-center gap-2">
                    <input type="radio" name="replace" checked={!replace} onChange={() => setReplace(false)} data-testid="keep-mine" />
                    keep mine
                </label>
                <label className="flex items-center gap-2">
                    <input type="radio" name="replace" checked={replace} onChange={() => setReplace(true)} data-testid="use-file" />
                    use what the file says
                </label>
            </fieldset>
            {said && <p role="alert" data-testid="said">{said}</p>}
            <DialogFooter>
                <Button type="button" variant="outline" onClick={onCancel}>Cancel</Button>
                <Button type="submit" disabled={!file}>Bring in</Button>
            </DialogFooter>
        </form>
    );
};

/** The answer of `import_list`, with the plugin's sentence for each line left out. */
export const BroughtIn = ({ result, onDone }: { result: Imported; onDone: () => void }) => (
    <div className="space-y-4 text-sm" data-testid="brought-in">
        <DialogHeader>
            <DialogTitle>Brought in</DialogTitle>
        </DialogHeader>
        <p>{broughtIn(result)}</p>
        {result.skipped.length > 0 && (
            <>
                <p>Left out:</p>
                <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2">
                    {result.skipped.map((skipped, i) => (
                        <div key={i} className="contents" data-testid="left-out">
                            <dt className="font-medium">{skipped.account}</dt>
                            <dd>{skipped.text}</dd>
                        </div>
                    ))}
                </dl>
            </>
        )}
        <DialogFooter>
            <Button type="button" onClick={onDone}>Done</Button>
        </DialogFooter>
    </div>
);
