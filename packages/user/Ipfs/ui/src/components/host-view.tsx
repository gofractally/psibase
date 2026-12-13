// THE FILES THE ACCOUNT KEEPS AT ONE OF ITS HOSTS (mockups/host-files.html):
// the list, and what a press does to a file. Every call goes to the page's
// own plugin through `hostFiles` (lib/host-files.ts), so a file is
// replaced, deleted or made public only after the page's own confirm.
//
// SHOWN HERE ONLY WHAT SOMETHING ANSWERS TODAY. The mock's lines for what
// the account has used and paid, "Pay ahead", "Choose hosts" and a
// folder's own level are not here: nothing answers them yet.
import { Lock, LockOpen, Server } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { useConfirm } from "@/components/confirm-sheet";

import { type HostFile, type HostsPlugin, type MyHost, NotConfirmed, READ, foldersOf, hostFiles, isUnder, readFile, readersOf, whoReads } from "@/lib/host-files";
import { sizeOf, why } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";

/** Whether Files may reach a host outside the network: the dock's answer (`dock.hosts` of common-lib). */
export interface Reach {
    allow(domain: string, options?: { ask?: boolean }): Promise<boolean>;
}

/**
 * The places besides the network: each host the account chose. `strip`: the
 * same on a narrow screen, where there is no side list, in one line with
 * the network first.
 */
export const HostPlaces = ({ hosts, at, onGo, strip }: { hosts: MyHost[]; at: string | null; onGo: (domain: string | null) => void; strip?: boolean }) => {
    if (strip)
        return (
            <nav aria-label="Where your files are kept" data-testid="host-strip" className="flex gap-2 overflow-x-auto border-b px-4 py-2 md:hidden">
                {[null, ...hosts.map((host) => host.domain)].map((domain) => (
                    <button
                        key={domain ?? ""}
                        type="button"
                        aria-current={at === domain ? "page" : undefined}
                        className={cn("shrink-0 rounded-full border px-3 py-1.5 text-sm", at === domain && "bg-muted font-semibold")}
                        onClick={() => onGo(domain)}
                    >
                        {domain ?? "The network"}
                    </button>
                ))}
            </nav>
        );
    const place = (on: boolean) =>
        cn(
            "hover:bg-muted/60 focus-visible:ring-ring/50 flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm outline-none focus-visible:ring-2",
            on && "bg-muted font-semibold",
        );
    return (
        <nav aria-label="Your hosts" data-testid="host-places" className="mt-4">
            <h2 className="text-muted-foreground px-2 pb-1 text-xs font-semibold uppercase tracking-wider">Kept at your hosts</h2>
            <ul>
                {hosts.map((host) => (
                    <li key={host.domain}>
                        <button
                            type="button"
                            data-testid="host-place"
                            data-domain={host.domain}
                            aria-current={at === host.domain ? "page" : undefined}
                            className={place(at === host.domain)}
                            onClick={() => onGo(host.domain)}
                        >
                            <Server className="text-muted-foreground size-4 shrink-0" aria-hidden />
                            <span className="min-w-0">
                                <span className="block truncate">{host.domain}</span>
                                <span className="text-muted-foreground block truncate text-xs font-normal">Run by @{host.account}</span>
                            </span>
                        </button>
                    </li>
                ))}
            </ul>
        </nav>
    );
};

const LEVELS: { read: number; title: string; small: (host: string) => string }[] = [
    { read: READ.ALONE, title: "Only you", small: () => "The host hands it to nobody else." },
    { read: READ.LIST, title: "People you name", small: () => "Each signs in at the host and pays for what they read." },
    { read: READ.SIGNED_IN, title: "Anyone signed in at this host", small: () => "Anyone with an account who has the link. They pay for what they read." },
    {
        read: READ.PUBLIC,
        title: "Anyone, with no sign-in (public)",
        small: (host) => `You pay @${host} for the reads by people who are not signed in, for as long as it stays public. You are asked once more before this is done.`,
    },
];

type Sharing = { path: string; folder: boolean; read: number; readers: string; sealed: boolean; files: number; size: number };

/** "Who can read …?": who the host hands the file, or every file of the folder, to. */
const ShareSheet = ({
    sharing,
    host,
    onChange,
    onSave,
    onCancel,
}: {
    sharing: Sharing;
    host: MyHost;
    onChange: (next: Sharing) => void;
    onSave: () => void;
    onCancel: () => void;
}) => {
    const named = readersOf(sharing.readers);
    const nobody = sharing.read === READ.LIST && named.length === 0;
    return (
        <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="share-title"
            data-testid="share-sheet"
            className="fixed inset-0 z-40 grid place-items-end bg-black/50 sm:place-items-center"
            onClick={(event) => event.target === event.currentTarget && onCancel()}
            onKeyDown={(event) => event.key === "Escape" && onCancel()}
        >
            <div className="bg-background max-h-[92svh] w-full max-w-lg space-y-3 overflow-y-auto rounded-t-xl border p-5 sm:rounded-xl">
                <h2 id="share-title" className="text-lg font-semibold break-words">
                    Who can read {sharing.folder ? "the folder " : ""}
                    {sharing.path}?
                </h2>
                <p className="text-muted-foreground text-sm">
                    {sharing.folder
                        ? `${sharing.files === 1 ? "The 1 file" : `All ${sharing.files} files`} in it now, and every file you put into it later.`
                        : `${sizeOf(sharing.size)}, kept at ${host.domain}.`}{" "}
                    This is about who the host hands {sharing.folder ? "them" : "it"} to.
                    {sharing.sealed ? "" : ` ${sharing.folder ? "What is not sealed" : "It is not sealed, so"} whoever is handed it can read it; so could the host's operator.`}
                </p>
                <div role="radiogroup" aria-label="Who can read" className="space-y-2">
                    {LEVELS.map((level) => (
                        <label
                            key={level.read}
                            className={cn("flex cursor-pointer items-start gap-3 rounded-lg border p-3", sharing.read === level.read && "border-primary ring-primary ring-1")}
                        >
                            <input
                                type="radio"
                                name="read"
                                className="mt-1"
                                data-testid={`share-level-${level.read}`}
                                checked={sharing.read === level.read}
                                onChange={() => onChange({ ...sharing, read: level.read })}
                            />
                            <span className="min-w-0">
                                <span className="block text-sm font-semibold">{level.title}</span>
                                <span className={cn("block text-sm", level.read === READ.PUBLIC ? "text-amber-700 dark:text-amber-400" : "text-muted-foreground")}>
                                    {level.small(host.account)}
                                </span>
                                {level.read === READ.LIST && sharing.read === READ.LIST && (
                                    <input
                                        type="text"
                                        data-testid="share-readers"
                                        aria-label="Accounts that may read, separated by spaces"
                                        placeholder="bob carol"
                                        autoCapitalize="none"
                                        spellCheck={false}
                                        className="border-input bg-background focus-visible:ring-ring/50 mt-2 h-9 w-full rounded-md border px-2 text-sm outline-none focus-visible:ring-2"
                                        value={sharing.readers}
                                        onChange={(event) => onChange({ ...sharing, readers: event.target.value })}
                                    />
                                )}
                            </span>
                        </label>
                    ))}
                </div>
                {sharing.sealed && sharing.read !== READ.ALONE && (
                    <p className="text-sm text-amber-700 dark:text-amber-400" data-testid="share-sealed">
                        {sharing.folder ? "Files in it are sealed." : "This file is sealed."} The people you share with are handed {sharing.folder ? "them" : "it"}, and cannot open{" "}
                        {sharing.folder ? "them" : "it"} yet: giving them the key is not built.
                    </p>
                )}
                {nobody && <p className="text-muted-foreground text-sm">Name at least one account.</p>}
                <div className="flex justify-end gap-2 pt-2">
                    <Button variant="outline" onClick={onCancel}>Cancel</Button>
                    <Button onClick={onSave} disabled={nobody} data-testid="share-save">Save</Button>
                </div>
            </div>
        </div>
    );
};

/** The list's order, as a file manager's: in a folder, each folder in it (the same way), then its own files by name. */
const byFolder = (a: Pick<HostFile, "path">, b: Pick<HostFile, "path">): number => {
    const [one, other] = [a.path.split("/"), b.path.split("/")];
    for (let depth = 0; ; depth++) {
        const [last, lastOther] = [depth === one.length - 1, depth === other.length - 1];
        if (last !== lastOther) return last ? 1 : -1;
        if (one[depth] !== other[depth]) return one[depth] < other[depth] ? -1 : 1;
        if (last) return 0;
    }
};
const depthOf = (path: string) => path.split("/").length - 1;
const INDENT = 1.25;

/** Why a host could not be used, in the person's words. */
const hostWhy = (error: unknown): string => {
    const said = String((error as { message?: string })?.message ?? error);
    if (/published no key roots|no-roots/.test(said))
        return "This account has not published its keys yet. A host takes your files only with your signature, and checks it against keys this account publishes on the network. Publish them in Home, under your account; nothing can be stored at a host until then.";
    return why(error);
};

export interface HostViewProps {
    plugin: HostsPlugin;
    reach: Reach;
    host: MyHost;
    /** Hands a file read back to the person's device. */
    onSave: (parts: Uint8Array[], name: string) => void;
}

type Note = { text: string; bad?: boolean };

export const HostView = ({ plugin, reach, host, onSave }: HostViewProps) => {
    const { domain } = host;
    const [confirm, confirmSheet] = useConfirm(host.account);
    const store = useMemo(() => hostFiles(plugin, domain, confirm), [plugin, domain, confirm]);
    /** Whether the dock lets Files reach this host: not known yet, yes, not yet, or why it cannot be asked. */
    const [reached, setReached] = useState<"asking" | "yes" | "no" | { fault: string }>("asking");
    const [files, setFiles] = useState<HostFile[] | null>(null);
    const [failure, setFailure] = useState<string | null>(null);
    const [notes, setNotes] = useState<Record<string, Note>>({});
    const [sealed, setSealed] = useState(true);
    const [sharing, setSharing] = useState<Sharing | null>(null);
    const [sending, setSending] = useState<string | null>(null);
    const picker = useRef<HTMLInputElement>(null);
    const replacer = useRef<HTMLInputElement>(null);
    const replacing = useRef<HostFile | null>(null);
    const reading = useRef(0);

    const say = useCallback(
        (path: string, note: Note | null) =>
            setNotes((was) => {
                const next = { ...was };
                if (note) next[path] = note;
                else delete next[path];
                return next;
            }),
        [],
    );

    const reload = useCallback(async () => {
        const mine = ++reading.current;
        try {
            const got = await store.list();
            if (mine !== reading.current) return;
            setFiles([...got].sort(byFolder));
            setFailure(null);
        } catch (error) {
            if (mine === reading.current) setFailure(hostWhy(error));
        }
    }, [store]);

    const refusal = (error: unknown) =>
        (error as { reason?: string })?.reason === "no-dock"
            ? "A host outside the network is reached through Home. Open Files in Home to see what you keep here."
            : `Home could not be asked about ${domain}: ${why(error)}`;

    useEffect(() => {
        let off = false;
        reading.current++;
        setReached("asking");
        setFiles(null);
        setFailure(null);
        setNotes({});
        setSharing(null);
        reach.allow(domain).then(
            (yes) => !off && setReached(yes ? "yes" : "no"),
            (error) => !off && setReached({ fault: refusal(error) }),
        );
        return () => {
            off = true;
        };
        // (`refusal` is of `domain` alone.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [reach, domain]);

    useEffect(() => {
        if (reached === "yes") void reload();
    }, [reached, reload]);

    /** Something done to a file: why it failed is said under its row; a "no" to the page's question says nothing. */
    const act = async (path: string, run: () => Promise<unknown>) => {
        say(path, null);
        try {
            await run();
        } catch (error) {
            if (!(error instanceof NotConfirmed)) say(path, { text: hostWhy(error), bad: true });
        }
        await reload();
    };

    const put = async (path: string, file: Blob, seal: boolean) => {
        setSending(path);
        await act(path, async () => {
            await store.put(path, file, seal, (sent) => say(path, { text: `Storing: ${Math.floor((100 * sent) / Math.max(file.size, 1))}%` }));
            say(path, null);
        });
        setSending(null);
    };

    const download = (file: HostFile) =>
        act(file.path, async () => {
            say(file.path, { text: "Downloading…" });
            const parts = await readFile(store, file, (got) => say(file.path, { text: `Downloading: ${Math.floor((100 * got) / Math.max(file.parts.length, 1))}%` }));
            onSave(parts, file.path.split("/").pop() ?? file.path);
            say(file.path, null);
        });

    const share = () => {
        if (!sharing) return;
        const { path, read, readers } = sharing;
        setSharing(null);
        void act(path, () => store.share(path, read, read === READ.LIST ? readersOf(readers) : []));
    };

    const head = (
        <div className="border-b px-4 py-3" data-testid="host-head">
            <h2 className="flex flex-wrap items-center gap-2 text-lg font-semibold">
                <span className="break-all">{domain}</span>
                {reached === "yes" && files && !failure && (
                    <span className="rounded-full border border-emerald-600 px-2 text-xs font-normal dark:border-emerald-400" data-testid="host-reachable">
                        Reachable
                    </span>
                )}
            </h2>
            <p className="text-muted-foreground text-sm">
                Run by @{host.account}
                {host.name ? ` (${host.name})` : ""}.{" "}
                {files && <span data-testid="host-kept">{sizeOf(files.reduce((sum, file) => sum + Number(file.size), 0))} kept here.</span>}
            </p>
        </div>
    );

    if (reached !== "yes")
        return (
            <div data-testid="host-view" data-domain={domain}>
                {head}
                {reached === "asking" ? (
                    <p className="text-muted-foreground p-4 text-sm" role="status">Asking Home…</p>
                ) : reached === "no" ? (
                    <div className="m-4 flex flex-wrap items-center gap-3 rounded-lg border border-amber-600 p-3 text-sm dark:border-amber-400" data-testid="host-not-allowed">
                        <div className="min-w-60 flex-1">
                            <p className="font-semibold">Files has not been allowed to reach {domain} yet.</p>
                            <p className="text-muted-foreground">
                                {domain} is outside the network. Home asks you once whether Files may contact it; you can take that back in Home at any time.
                            </p>
                        </div>
                        <Button
                            data-testid="host-allow"
                            onClick={() =>
                                reach.allow(domain, { ask: true }).then(
                                    (yes) => setReached(yes ? "yes" : "no"),
                                    (error) => setReached({ fault: refusal(error) }),
                                )
                            }
                        >
                            Allow {domain}
                        </Button>
                    </div>
                ) : (
                    <p className="text-destructive p-4 text-sm" role="alert" data-testid="host-fault">{reached.fault}</p>
                )}
            </div>
        );

    const folders = files ? foldersOf(files) : [];
    type Row = { folder: string } | { file: HostFile };
    const rows: Row[] = [];
    {
        const shown = new Set<string>();
        for (const file of files ?? []) {
            for (const folder of folders) {
                if (!isUnder(file.path, folder) || file.path === folder || shown.has(folder)) continue;
                shown.add(folder);
                rows.push({ folder });
            }
            rows.push({ file });
        }
    }
    const link = "text-primary rounded px-1.5 py-1 text-sm font-semibold hover:underline disabled:opacity-50";

    return (
        <div data-testid="host-view" data-domain={domain} className="flex min-w-0 flex-1 flex-col">
            {head}
            <div className="flex flex-wrap items-center gap-3 px-4 py-2.5">
                <span className="text-sm font-semibold">
                    {domain} <span className="text-muted-foreground font-normal">/ all files</span>
                </span>
                <span className="flex-1" />
                <label className="flex items-center gap-2 text-sm">
                    <input type="checkbox" data-testid="host-seal" checked={sealed} onChange={(event) => setSealed(event.target.checked)} />
                    <span>
                        Seal what I upload
                        <span className="text-muted-foreground block text-xs">{sealed ? "Only you can open it." : "Not sealed: the host's operator could read it."}</span>
                    </span>
                </label>
                <Button size="sm" disabled={!!failure || !files || !!sending} onClick={() => picker.current?.click()} data-testid="host-upload">
                    Upload files
                </Button>
            </div>
            {failure && (
                <div className="p-4 text-sm" role="alert" data-testid="host-failure">
                    <p className="text-destructive">What you keep at {domain} could not be read: {failure}</p>
                    <Button className="mt-3" variant="outline" onClick={() => void reload()}>Try again</Button>
                </div>
            )}
            {!files && !failure && <p className="text-muted-foreground p-4 text-sm" role="status">Reading what you keep at {domain}…</p>}
            {files && (
                <ul className="px-2 pb-8" data-testid="host-list" aria-label={`Files kept at ${domain}`}>
                    {rows.map((row) =>
                        "folder" in row ? (
                            <li key={`${row.folder}/`} data-testid="host-folder" data-path={row.folder} style={{ paddingLeft: `${0.5 + depthOf(row.folder) * INDENT}rem` }} className="bg-muted/40 flex flex-wrap items-center gap-2 border-b py-2 pr-2 text-sm">
                                <span className="min-w-0 flex-1 font-semibold break-all">{row.folder}/</span>
                                <button type="button" className={link} data-testid="host-share" onClick={() => {
                                    const under = files.filter((file) => isUnder(file.path, row.folder));
                                    setSharing({ path: row.folder, folder: true, read: READ.ALONE, readers: "", sealed: under.some((file) => file.sealed_key !== ""), files: under.length, size: under.reduce((sum, file) => sum + Number(file.size), 0) });
                                }}>
                                    Share…
                                </button>
                            </li>
                        ) : (
                            <li key={row.file.path} data-testid="host-file" data-path={row.file.path} style={{ paddingLeft: `${0.5 + depthOf(row.file.path) * INDENT}rem` }} className="border-b py-2 pr-2 text-sm">
                                <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                                    {row.file.sealed_key !== "" ? <Lock className="text-muted-foreground size-4 shrink-0" aria-hidden /> : <LockOpen className="text-muted-foreground size-4 shrink-0" aria-hidden />}
                                    <span className="min-w-40 flex-1">
                                        <span className="block break-all" data-testid="host-file-name">{row.file.path.split("/").pop()}</span>
                                        <span className="text-muted-foreground block text-xs" data-testid="host-file-sealed">
                                            {row.file.sealed_key !== "" ? "Sealed: only you can open it" : "Not sealed: the host's operator could read it"}
                                        </span>
                                    </span>
                                    <span className="text-muted-foreground w-20 text-right tabular-nums">{sizeOf(Number(row.file.size))}</span>
                                    <span className="w-44 min-w-0" data-testid="host-file-who">
                                        <span className={cn("block truncate", row.file.read === READ.PUBLIC && "font-semibold text-amber-700 dark:text-amber-400")}>{whoReads(row.file)}</span>
                                        {row.file.read === READ.PUBLIC && <span className="text-muted-foreground block text-xs">you pay for reads by people who are not signed in</span>}
                                    </span>
                                    <span className="flex flex-wrap justify-end">
                                        <button type="button" className={link} data-testid="host-download" onClick={() => void download(row.file)}>Download</button>
                                        <button type="button" className={link} data-testid="host-replace" disabled={!!sending} onClick={() => { replacing.current = row.file; replacer.current?.click(); }}>Replace…</button>
                                        <button type="button" className={link} data-testid="host-share" onClick={() => setSharing({ path: row.file.path, folder: false, read: row.file.read, readers: row.file.readers.join(" "), sealed: row.file.sealed_key !== "", files: 1, size: Number(row.file.size) })}>Share…</button>
                                        <button type="button" className={cn(link, "text-destructive")} data-testid="host-delete" onClick={() => void act(row.file.path, () => store.remove(row.file.path))}>Delete</button>
                                    </span>
                                </div>
                                {notes[row.file.path] && (
                                    <p role={notes[row.file.path].bad ? "alert" : "status"} data-testid="host-note" className={cn("mt-1 pl-7 text-xs", notes[row.file.path].bad ? "text-destructive" : "text-muted-foreground")}>
                                        {notes[row.file.path].text}
                                    </p>
                                )}
                            </li>
                        ),
                    )}
                    {/* What is said of a file that is not in the list (one being stored for the first time, or refused). */}
                    {Object.entries(notes)
                        .filter(([path]) => !files.some((file) => file.path === path))
                        .map(([path, note]) => (
                            <li key={`note:${path}`} data-testid="host-note" data-path={path} role={note.bad ? "alert" : "status"} className={cn("border-b px-2 py-2 text-sm", note.bad ? "text-destructive" : "text-muted-foreground")}>
                                <span className="text-foreground break-all">{path}</span>: {note.text}
                            </li>
                        ))}
                </ul>
            )}
            {files && files.length === 0 && !failure && (
                <p className="text-muted-foreground px-4 py-6 text-sm" data-testid="host-empty">
                    Nothing is kept at {domain} yet. Upload files to keep them here.
                </p>
            )}
            <input ref={picker} type="file" multiple hidden data-testid="host-files-input" aria-label={`Files to keep at ${domain}`}
                onChange={(event) => {
                    const picked = Array.from(event.target.files ?? []);
                    event.target.value = "";
                    void (async () => {
                        for (const file of picked) await put(file.name, file, sealed);
                    })();
                }} />
            <input ref={replacer} type="file" hidden data-testid="host-replace-input" aria-label="The file to put in its place"
                onChange={(event) => {
                    const file = event.target.files?.[0];
                    const old = replacing.current;
                    event.target.value = "";
                    replacing.current = null;
                    // In its place: at the same name, and sealed or not as the file there is.
                    if (file && old) void put(old.path, file, old.sealed_key !== "");
                }} />
            {sharing && <ShareSheet sharing={sharing} host={host} onChange={setSharing} onSave={share} onCancel={() => setSharing(null)} />}
            {confirmSheet}
        </div>
    );
};
