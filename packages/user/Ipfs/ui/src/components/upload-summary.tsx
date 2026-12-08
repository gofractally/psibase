import type { Cost, Tier } from "@/lib/plugin";

import { TIER } from "@/lib/plugin";
import { PRICE_NOTE, num, priceOf, sizeOf } from "@/lib/words";

export type SummaryFile = { name: string; size: number; replaces: boolean };

export interface UploadSummaryProps {
    /** The folder they go to, as the page names it ("site"; "your files" for the top). */
    target: string;
    files: SummaryFile[];
    /** A dropped folder's name, when what is added is one folder. */
    folder?: string;
    tier: Tier;
    onTier?: (tier: Tier) => void;
    /** With a folder that may be put in place of the target: whether it is. */
    replace?: boolean;
    onReplace?: (replace: boolean) => void;
    /** How many files were read so far; none: all of them. */
    read?: number;
    /** What the plugin estimates; none: not asked yet. */
    cost?: Cost;
    /** The bytes the files are stored as (fewer than their size where they are stored compressed); none: not known yet. */
    stored?: number;
    /** Why nothing can be sent as it is (a name, a folder that is full). */
    fault?: string | null;
    /** Why reading or estimating failed. */
    error?: string | null;
}

const SHOWN = 8;

const Line = ({ label, value, note }: { label: string; value: string; note?: string }) => (
    <div className="flex items-baseline justify-between gap-4">
        <dt className="text-muted-foreground">{label}</dt>
        <dd className="text-right font-medium tabular-nums">
            {value}
            {note && <span className="text-muted-foreground font-normal"> {note}</span>}
        </dd>
    </div>
);

/** What dialog 2 says. The title of the dialog. */
export const uploadTitle = ({ files, folder, target }: Pick<UploadSummaryProps, "files" | "folder" | "target">) =>
    folder
        ? `Add the folder "${folder}" to ${target}`
        : `Add ${files.length === 1 ? "1 file" : `${files.length} files`} to ${target}`;

/**
 * Dialog 2, before an upload: the files, where their bytes are kept, what
 * the network already has, the new storage and what it costs.
 */
export const UploadSummary = ({
    target,
    files,
    folder,
    tier,
    onTier,
    replace,
    onReplace,
    read,
    cost,
    stored,
    fault,
    error,
}: UploadSummaryProps) => {
    const total = files.reduce((sum, file) => sum + file.size, 0);
    const fresh = cost ? num(cost.bytes) : 0;
    const price = cost ? priceOf(cost) : null;
    return (
        <div className="space-y-4 text-sm" data-testid="upload-summary">
            <ul className="max-h-48 space-y-1 overflow-y-auto" aria-label="Files to add">
                {files.slice(0, SHOWN).map((file) => (
                    <li key={file.name} className="flex items-baseline gap-3">
                        <span className="min-w-0 flex-1 truncate">{file.name}</span>
                        <span className="text-muted-foreground tabular-nums">{sizeOf(file.size)}</span>
                        {file.replaces && (
                            <span className="text-muted-foreground">replaces the one there</span>
                        )}
                    </li>
                ))}
                {files.length > SHOWN && (
                    <li className="text-muted-foreground">and {files.length - SHOWN} more</li>
                )}
            </ul>

            {onReplace && folder && (
                <fieldset className="space-y-1">
                    <legend className="text-muted-foreground mb-1">Put the folder:</legend>
                    <label className="flex items-center gap-2">
                        <input type="radio" name="where" checked={!replace} onChange={() => onReplace(false)} />
                        inside {target}, as &quot;{folder}&quot;
                    </label>
                    <label className="flex items-center gap-2">
                        <input type="radio" name="where" checked={!!replace} onChange={() => onReplace(true)} />
                        in place of everything in {target} (they switch in one step)
                    </label>
                </fieldset>
            )}

            <fieldset className="flex flex-wrap items-center gap-x-5 gap-y-1">
                <legend className="text-muted-foreground float-left mr-3">Keep them:</legend>
                <label className="flex items-center gap-2">
                    <input
                        type="radio"
                        name="tier"
                        checked={tier === TIER.pages}
                        onChange={() => onTier?.(TIER.pages)}
                    />
                    for pages and apps
                </label>
                <label className="flex items-center gap-2">
                    <input
                        type="radio"
                        name="tier"
                        checked={tier === TIER.contracts}
                        onChange={() => onTier?.(TIER.contracts)}
                    />
                    for contracts
                </label>
            </fieldset>
            <p className="text-muted-foreground text-xs">
                {tier === TIER.pages
                    ? "Every node keeps and serves them. No contract can read them."
                    : "Kept where a contract can read them: what a service's code needs. This costs more."}
            </p>

            {fault ? (
                <p role="alert" className="text-destructive">{fault}</p>
            ) : error ? (
                <p role="alert" className="text-destructive">{error}</p>
            ) : !cost ? (
                <p role="status" className="text-muted-foreground">
                    Reading the files to see what the network already has
                    {read !== undefined && files.length > 1 ? ` (${read} of ${files.length})` : ""}…
                </p>
            ) : (
                <>
                    <dl className="space-y-1">
                        {tier === TIER.contracts ? (
                            <Line
                                label="Already stored on the network:"
                                value={sizeOf(Math.max(0, total - fresh))}
                                note="(not sent)"
                            />
                        ) : (
                            // Kept for pages and apps, a file's bytes are
                            // not what the chain counts: the plugin's
                            // figure is the record of each part, and says
                            // nothing of what the network already has.
                            <Line label="Size of the files:" value={sizeOf(total)} />
                        )}
                        {stored !== undefined && stored < total && (
                            <Line label="Stored compressed as:" value={sizeOf(stored)} />
                        )}
                        <Line label="New storage:" value={sizeOf(fresh)} />
                        {price && <Line label="Estimated cost:" value={price} />}
                    </dl>
                    {tier === TIER.pages && (
                        <p className="text-muted-foreground text-xs">
                            Kept for pages and apps, the storage counted is a
                            small record of each file, not its size.
                        </p>
                    )}
                    {price && (
                        <p className="text-muted-foreground text-xs">
                            {PRICE_NOTE} Unpinning the files later refunds the price of
                            storage on that day, less the network's fee.
                        </p>
                    )}
                </>
            )}
        </div>
    );
};
