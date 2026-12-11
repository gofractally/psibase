// The "Apps" section of the file manager: every app that keeps files for
// the user in `apps/<app>/` of their files, or may. What each uses of what
// it was given, and the user's say over it: another amount, stop (the
// files stay), stop and delete its files (asked first), allow again.
import { type FormEvent, useState } from "react";

import { useApps } from "@/hooks/use-apps";
import { type Unit, againQuota, amountOf, deleteTitle, isUnit, noteOf, quotaOf, usageOf } from "@/lib/apps";
import type { AppFolder, FilesPlugin } from "@/lib/plugin";
import { num, sizeOf } from "@/lib/words";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

const FIELD =
    "border-input bg-background focus-visible:ring-ring/50 h-8 rounded-md border px-2 text-sm outline-none focus-visible:ring-2";

/**
 * The small form of "Change quota": a number of KB or MB, 1 KB to 1 TB.
 * (`noValidate`: why an amount is not taken is said here in the page's own
 * words, not in the browser's bubble.)
 */
const QuotaForm = ({
    folder,
    busy,
    onGive,
    onCancel,
}: {
    folder: AppFolder;
    busy: boolean;
    onGive: (bytes: number) => void;
    onCancel: () => void;
}) => {
    const [start] = useState(() => amountOf(num(folder.quota)));
    const [amount, setAmount] = useState(start.amount);
    const [unit, setUnit] = useState<Unit>(start.unit);
    const [fault, setFault] = useState<string | null>(null);
    const submit = (event: FormEvent) => {
        event.preventDefault();
        const got = quotaOf(amount, unit);
        if ("fault" in got) return setFault(got.fault);
        setFault(null);
        onGive(got.bytes);
    };
    return (
        <form noValidate className="mt-2 flex flex-wrap items-center gap-2" onSubmit={submit} data-testid={`app-quota-form-${folder.app}`}>
            <label className="text-muted-foreground text-sm" htmlFor={`app-quota-amount-${folder.app}`}>
                {folder.app} may keep up to
            </label>
            <input
                id={`app-quota-amount-${folder.app}`}
                data-testid={`app-quota-amount-${folder.app}`}
                className={`${FIELD} w-24 tabular-nums`}
                type="number"
                inputMode="numeric"
                min={1}
                step={1}
                autoFocus
                value={amount}
                onChange={(event) => { setAmount(event.target.value); setFault(null); }}
            />
            <select
                data-testid={`app-quota-unit-${folder.app}`}
                aria-label="Unit"
                className={FIELD}
                value={unit}
                onChange={(event) => { if (isUnit(event.target.value)) setUnit(event.target.value); setFault(null); }}
            >
                <option value="KB">KB</option>
                <option value="MB">MB</option>
            </select>
            <Button type="submit" size="sm" disabled={busy} data-testid={`app-quota-save-${folder.app}`}>Save</Button>
            <Button type="button" size="sm" variant="outline" onClick={onCancel}>Cancel</Button>
            {fault && (
                <p role="alert" className="text-destructive w-full text-xs" data-testid={`app-quota-fault-${folder.app}`}>
                    {fault}
                </p>
            )}
        </form>
    );
};

export const AppsSection = ({ plugin, user }: { plugin: FilesPlugin; user: string | undefined }) => {
    const apps = useApps(plugin, user);
    const [editing, setEditing] = useState<string | null>(null);
    const [deleting, setDeleting] = useState<AppFolder | null>(null);

    // Only for somebody signed in: nobody's apps are nobody's.
    if (!user) return null;
    const { folders } = apps;

    return (
        <section className="border-t px-4 py-4" aria-labelledby="apps-heading" data-testid="apps-section">
            <h2 id="apps-heading" className="text-sm font-semibold">Apps</h2>
            <p className="text-muted-foreground text-xs">
                Apps you let keep files for you. Each has its own folder inside &quot;apps&quot; in your files and can use only that.
            </p>
            {apps.failure ? (
                <div className="mt-2 text-sm" role="alert" data-testid="apps-failure">
                    <p className="text-destructive">The apps could not be read: {apps.failure}</p>
                    <Button className="mt-2" size="sm" variant="outline" onClick={() => void apps.reload()}>Try again</Button>
                </div>
            ) : !folders ? (
                <p className="text-muted-foreground mt-2 text-sm" role="status">Reading…</p>
            ) : folders.length === 0 ? (
                <p className="text-muted-foreground mt-2 text-sm" data-testid="apps-empty">No app keeps files for you.</p>
            ) : (
                <ul className="mt-2 divide-y rounded-lg border text-sm">
                    {folders.map((folder) => {
                        const { app } = folder;
                        const note = noteOf(folder);
                        const busy = !!apps.busy[app];
                        const fault = apps.faults[app];
                        return (
                            <li key={app} className="px-3 py-2.5" data-testid={`app-row-${app}`} data-app={app}>
                                <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                                    <div className="min-w-0 flex-1">
                                        <p className="truncate font-medium">{app}</p>
                                        <p className="text-muted-foreground text-xs tabular-nums" data-testid={`app-usage-${app}`}>
                                            {usageOf(folder)}
                                        </p>
                                        {note && <p className="text-muted-foreground text-xs" data-testid={`app-note-${app}`}>{note}</p>}
                                    </div>
                                    <span className="flex flex-wrap gap-2">
                                        {folder.granted ? (
                                            <>
                                                <Button size="sm" variant="outline" disabled={busy} data-testid={`app-quota-${app}`}
                                                    onClick={() => setEditing(editing === app ? null : app)}>
                                                    Change quota
                                                </Button>
                                                <Button size="sm" variant="outline" disabled={busy} data-testid={`app-stop-${app}`}
                                                    onClick={() => { setEditing(null); void apps.end(app, false); }}>
                                                    Stop
                                                </Button>
                                            </>
                                        ) : (
                                            <Button size="sm" variant="outline" disabled={busy} data-testid={`app-allow-${app}`}
                                                onClick={() => void apps.setQuota(app, againQuota(folder, apps.quotaBefore(app)))}>
                                                Allow again
                                            </Button>
                                        )}
                                        {folder.granted && (
                                            <Button size="sm" variant="outline" disabled={busy} data-testid={`app-delete-${app}`}
                                                onClick={() => { setEditing(null); setDeleting(folder); }}>
                                                Stop and delete its files
                                            </Button>
                                        )}
                                    </span>
                                </div>
                                {editing === app && folder.granted && (
                                    <QuotaForm
                                        folder={folder}
                                        busy={busy}
                                        onCancel={() => setEditing(null)}
                                        onGive={(bytes) => void apps.setQuota(app, bytes).then((ok) => ok && setEditing(null))}
                                    />
                                )}
                                {fault && (
                                    <p role="alert" className="text-destructive mt-1 text-xs" data-testid={`app-fault-${app}`}>
                                        {fault}
                                    </p>
                                )}
                            </li>
                        );
                    })}
                </ul>
            )}

            <Dialog open={!!deleting} onOpenChange={(open) => !open && setDeleting(null)}>
                <DialogContent data-testid="app-delete-dialog">
                    {deleting && (
                        <>
                            <DialogHeader>
                                <DialogTitle>{deleteTitle(deleting.app)}</DialogTitle>
                                <DialogDescription>
                                    {deleting.app} may no longer keep files for you, and everything in its folder
                                    {num(deleting.used) > 0 ? ` (${sizeOf(num(deleting.used))})` : ""} leaves your files.
                                    Files that nobody else keeps are removed from the network.
                                </DialogDescription>
                            </DialogHeader>
                            <DialogFooter>
                                <Button variant="outline" onClick={() => setDeleting(null)}>Keep</Button>
                                <Button
                                    variant="destructive"
                                    data-testid="confirm-app-delete"
                                    onClick={() => {
                                        const { app } = deleting;
                                        setDeleting(null);
                                        void apps.end(app, true);
                                    }}
                                >
                                    Stop and delete
                                </Button>
                            </DialogFooter>
                        </>
                    )}
                </DialogContent>
            </Dialog>
        </section>
    );
};
