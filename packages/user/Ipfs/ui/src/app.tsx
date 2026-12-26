// The Files page: one screen (../MOCK.md, screens 1, 4 and 5) with two
// dialogs (2: before an upload; 3: before an unpin). Every action is a
// method of the client plugin; the list is drawn again when the plugin
// says the folder changed, never from a command's own return.
import { FolderPlus, FolderUp, Upload as UploadIcon } from "lucide-react";
import { type DragEvent, useCallback, useEffect, useRef, useState } from "react";

import { AppsSection } from "@/components/apps-section";
import { FileList, type RowAction, type RowNote } from "@/components/file-list";
import { FolderTree, topName } from "@/components/folder-tree";
import { HostPlaces, HostView, type Reach } from "@/components/host-view";
import { Landing, NothingThere } from "@/components/landing";
import { SiteBanner } from "@/components/site-banner";
import { UnpinSummary, unpinTitle } from "@/components/unpin-summary";
import { UploadSummary, uploadTitle } from "@/components/upload-summary";
import { type StripRow, UploadsStrip } from "@/components/uploads-strip";

import { useFiles } from "@/hooks/use-files";
import { fromOutside, pickedOfDrop, pickedOfFiles } from "@/lib/drop";
import {
    type Begun,
    type Picked,
    type Plan,
    canReplace,
    cancel,
    download,
    estimate,
    inPlaceOf,
    moveInto,
    planOf,
    prepare,
    rename,
} from "@/lib/files";
import { type HostsPlugin, type MyHost, myHosts } from "@/lib/host-files";
import { type Cost, type Entry, type FilesPlugin, TIER, type Tier } from "@/lib/plugin";
import {
    copyName,
    join,
    linkByContent,
    linkByName,
    nameFault,
    nameOf,
    namesOf,
    pathFault,
    roomFault,
    why,
    within,
} from "@/lib/words";

import { AccountMenu } from "@shared/components/account-menu";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

/** Dialog 2 as it stands: what is to be added, and what is known of it. */
type Pending = {
    key: number;
    folder: string;
    plan: Plan;
    tier: Tier;
    replace: boolean;
    fault: string | null;
};
type Prepared = { begun: Begun[]; read: number; cost?: Cost; error: string | null };

const save = (parts: Uint8Array[], type: string, name: string) => {
    const url = URL.createObjectURL(
        new Blob(parts as BlobPart[], { type: type || "application/octet-stream" }),
    );
    const link = document.createElement("a");
    link.href = url;
    link.download = name;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
};

const quoted = (path: string, mine: boolean, account: string) =>
    path === "/" ? (mine ? "your files" : `${account}'s files`) : `"${nameOf(path)}"`;

/**
 * `hosts`: the same plugin as far as a host's files go (`ipfs.hosts`), and
 * the dock's word on whether Files may reach a host outside the network.
 * Without it the page shows the network's files alone.
 */
export const App = ({ plugin, hosts }: { plugin: FilesPlugin; hosts?: { plugin: HostsPlugin; reach: Reach } }) => {
    const files = useFiles(plugin);
    const { opened, entries, user, place } = files;
    /** The hosts the account chose (none: not read, or it chose none), and the one whose files are shown instead of the network's. */
    const [mineAt, setMineAt] = useState<MyHost[]>([]);
    const [at, setAt] = useState<string | null>(null);
    const hostsPlugin = hosts?.plugin;
    useEffect(() => {
        setMineAt([]);
        setAt(null);
        if (!hostsPlugin || !user) return;
        let off = false;
        // (An account with no host, and a registry that cannot be read, show the same: no place but the network.)
        myHosts(hostsPlugin).then((got) => !off && setMineAt(got), () => undefined);
        return () => {
            off = true;
        };
    }, [hostsPlugin, user]);
    const { mutate: signIn } = useConnectAccount();

    const [notes, setNotes] = useState<Record<string, RowNote>>({});
    const [renaming, setRenaming] = useState<string | null>(null);
    const [creating, setCreating] = useState(false);
    const [pending, setPending] = useState<Pending | null>(null);
    const [prepared, setPrepared] = useState<Prepared | null>(null);
    const [unpinning, setUnpinning] = useState<{ entry: Entry; cost?: Cost; error: string | null; busy: boolean } | null>(null);
    const [moving, setMoving] = useState<{ entry: Entry; error: string | null } | null>(null);
    const [over, setOver] = useState(false);
    const filesInput = useRef<HTMLInputElement>(null);
    const folderInput = useRef<HTMLInputElement>(null);
    const againInput = useRef<HTMLInputElement>(null);
    const again = useRef<StripRow | null>(null);
    const [handed] = useState(() => new WeakSet<Begun[]>());

    const account = opened?.account ?? place?.account ?? "";
    const path = opened?.path ?? place?.path ?? "/";
    const mine = !!opened?.mine;
    /** A host's files are shown only in the account's own files. */
    const host = mine ? mineAt.find((one) => one.domain === at) : undefined;

    // Another folder: what was said under the rows of the last one is gone.
    useEffect(() => {
        setNotes({});
        setRenaming(null);
        setCreating(false);
    }, [account, path]);

    const say = useCallback(
        (name: string, note: RowNote | null) =>
            setNotes((was) => {
                const next = { ...was };
                if (note) next[name] = note;
                else delete next[name];
                return next;
            }),
        [],
    );

    /** A command about a row: why it failed is said under the row. */
    const act = useCallback(
        async (name: string, run: () => Promise<unknown>) => {
            say(name, null);
            try {
                await run();
                return true;
            } catch (error) {
                say(name, { text: why(error), bad: true });
                return false;
            }
        },
        [say],
    );

    // ---- dialog 2: before an upload ----

    const review = useCallback(
        (picked: Picked[], folder: string) => {
            if (picked.length === 0) return;
            const plan = planOf(picked, folder);
            const paths = [
                ...plan.files.map((file) => file.path),
                ...plan.trees.flatMap((tree) => tree.files.map((file) => join(tree.path, file.path))),
            ];
            const adding = [...plan.files.map((file) => nameOf(file.path)), ...plan.trees.map((tree) => tree.name)];
            const fault =
                paths.map(pathFault).find((found) => found) ??
                (folder === path ? roomFault(entries.map((entry) => entry.name), adding) : null);
            setPending({
                key: Date.now(),
                folder,
                plan,
                tier: TIER.pages,
                // A folder dropped on `site` itself is the website: put in its place.
                replace: canReplace(plan) && folder === "/site",
                fault,
            });
        },
        [entries, path],
    );

    const pendingKey = pending?.key;
    const pendingTier = pending?.tier;
    const pendingFault = pending?.fault;
    const pendingPlan = pending?.plan;
    useEffect(() => {
        if (pendingKey === undefined || pendingTier === undefined || !pendingPlan || pendingFault) {
            setPrepared(null);
            return;
        }
        const begun: Begun[] = [];
        let stop = false;
        setPrepared({ begun, read: 0, error: null });
        void (async () => {
            try {
                await prepare(plugin, pendingPlan, pendingTier, begun, () => stop, (read) =>
                    setPrepared((was) => (was && was.begun === begun ? { ...was, read } : was)),
                );
                if (stop) return;
                const cost = await estimate(plugin, begun.map((one) => one.id));
                if (!stop) setPrepared((was) => (was && was.begun === begun ? { ...was, cost } : was));
            } catch (error) {
                if (!stop) setPrepared((was) => (was && was.begun === begun ? { ...was, error: why(error) } : was));
            }
        })();
        return () => {
            stop = true;
            // Given up, or asked again for the other way of keeping them:
            // what was begun and not handed on to be sent is cancelled.
            if (!handed.has(begun)) void cancel(plugin, begun.map((one) => one.id));
        };
    }, [plugin, handed, pendingKey, pendingTier, pendingFault, pendingPlan]);

    const upload = () => {
        if (!pending || !prepared?.cost) return;
        handed.add(prepared.begun);
        const plan = pending.replace ? inPlaceOf(pending.plan, pending.folder) : pending.plan;
        void files.start(prepared.begun, plan);
        setPending(null);
    };

    const dropFiles = useCallback(
        (data: DataTransfer, folder: string | null) => {
            void pickedOfDrop(data).then((picked) => review(picked, folder ?? path));
        },
        [review, path],
    );

    // ---- the rows ----

    const moveRow = (from: string, folder: string) =>
        void act(nameOf(from), () => moveInto(plugin, from, folder));

    const copyText = async (name: string, text: string) => {
        try {
            await navigator.clipboard.writeText(text);
            say(name, { text: "Link copied." });
        } catch {
            say(name, { text });
        }
    };

    const onAction = (action: RowAction, entry: Entry) => {
        const at = join(path, entry.name);
        const origin = window.location.origin;
        switch (action) {
            case "download":
                void act(entry.name, async () => {
                    say(entry.name, { text: "Downloading…" });
                    const got = await download(plugin, account, at, (have, of) =>
                        say(entry.name, { text: `Downloading: ${Math.floor((100 * have) / Math.max(of, 1))}%` }),
                    );
                    if (!got) {
                        say(entry.name, { text: "This file is no longer there.", bad: true });
                        void files.reload();
                        return;
                    }
                    save(got.parts, got.type, entry.name);
                    say(entry.name, null);
                });
                break;
            case "rename":
                say(entry.name, null);
                setRenaming(entry.name);
                break;
            case "move":
                setMoving({ entry, error: null });
                break;
            case "copy":
                void act(entry.name, () =>
                    plugin.call("copy_to", {
                        from: at,
                        to: join(path, copyName(entry.name, entries.map((e) => e.name))),
                    }),
                );
                break;
            case "link":
                void copyText(entry.name, linkByName(origin, account, at, entry.kind));
                break;
            case "content":
                void copyText(entry.name, linkByContent(origin, entry));
                break;
            case "unpin":
                setUnpinning({ entry, error: null, busy: false });
                plugin.call("estimate_unpin", { path: at }).then(
                    (cost) => {
                        // None: the row is gone already; the list is read again.
                        if (!cost) {
                            setUnpinning(null);
                            void files.reload();
                        } else setUnpinning((was) => (was && was.entry === entry ? { ...was, cost } : was));
                    },
                    (error) => setUnpinning((was) => (was && was.entry === entry ? { ...was, error: why(error) } : was)),
                );
                break;
        }
    };

    const onName = (from: string | null, name: string) => {
        const row = from ?? "";
        if (from !== null && name === from) return setRenaming(null);
        const fault =
            nameFault(name) ??
            (entries.some((entry) => entry.name === name) ? `There is already a "${name}" here.` : null) ??
            (from === null ? pathFault(join(path, name)) : null);
        if (fault) return say(row, { text: fault, bad: true });
        if (from === null) {
            void act("", () => plugin.call("make_folder", { path: join(path, name) })).then(
                (ok) => ok && setCreating(false),
            );
        } else {
            setRenaming(null);
            void act(from, () => rename(plugin, path, from, name));
        }
    };

    const onOpen = (entry: Entry) =>
        entry.kind === "folder" ? files.go(account, join(path, entry.name)) : onAction("download", entry);

    // ---- drawing ----

    const behind = files.status.status === "stale" || files.status.status === "not live";
    const preparing = new Set((prepared?.begun ?? []).map((one) => one.id));
    const strip = files.strip.filter((row) => !preparing.has(row.upload.id) || row.held);
    const crumbs = namesOf(path);
    const target = pending ? quoted(pending.folder, true, account) : "";
    const summaryFiles = pending
        ? [
              ...pending.plan.files.map(({ file, path: to }) => ({
                  name: nameOf(to),
                  size: file.size,
                  replaces: pending.folder === path && entries.some((entry) => entry.name === nameOf(to)),
              })),
              ...pending.plan.trees.flatMap((tree) =>
                  tree.files.map(({ file, path: inner }) => ({
                      name: `${tree.name}/${inner}`,
                      size: file.size,
                      replaces: false,
                  })),
              ),
          ]
        : [];
    const oneFolder = pending && canReplace(pending.plan) ? pending.plan.trees[0].name : undefined;
    const known = [...new Set(["/", ...Object.entries(files.tree).flatMap(([folder, inner]) => [folder, ...inner.map((name) => join(folder, name))])])].sort();

    const listDrag = (event: DragEvent) => {
        if (!mine || !fromOutside(event.dataTransfer)) return;
        event.preventDefault();
        setOver(true);
    };

    const body = () => {
        if (user === undefined) return <p className="text-muted-foreground p-6 text-sm" role="status">Connecting…</p>;
        if (!place)
            return user === "" ? (
                <Landing onSignIn={() => signIn()} onOpen={(name) => files.go(name, "/")} />
            ) : null;
        if (files.failure)
            return (
                <div className="p-6 text-sm" role="alert" data-testid="failure">
                    <p className="text-destructive">These files could not be read: {files.failure}</p>
                    <Button className="mt-3" variant="outline" onClick={() => void files.reload()}>
                        Try again
                    </Button>
                </div>
            );
        if (!opened) return <p className="text-muted-foreground p-6 text-sm" role="status">Opening…</p>;
        if (!opened.found && !(opened.mine && opened.path === "/"))
            return (
                <NothingThere
                    account={opened.account}
                    mine={opened.mine}
                    folder={opened.path === "/" ? undefined : nameOf(opened.path)}
                    onTop={() => files.go(opened.account, "/")}
                />
            );
        return (
            <>
                {mine && mineAt.length > 0 && <HostPlaces strip hosts={mineAt} at={at} onGo={setAt} />}
                <div className={cn("flex flex-wrap items-center gap-2 border-b px-4 py-2.5", host && "hidden")}>
                    <nav aria-label="Path" className="flex min-w-0 flex-1 flex-wrap items-center gap-1 text-sm" data-testid="path">
                        <button
                            type="button"
                            className={cn("hover:underline", crumbs.length === 0 && "font-semibold")}
                            onClick={() => files.go(account, "/")}
                        >
                            {topName(account, mine)}
                        </button>
                        {crumbs.map((name, index) => (
                            <span key={index} className="flex items-center gap-1">
                                <span className="text-muted-foreground" aria-hidden>/</span>
                                <button
                                    type="button"
                                    className={cn("hover:underline", index === crumbs.length - 1 && "font-semibold")}
                                    onClick={() => files.go(account, `/${crumbs.slice(0, index + 1).join("/")}`)}
                                >
                                    {name}
                                </button>
                            </span>
                        ))}
                    </nav>
                    {mine && (
                        <span className="flex flex-wrap gap-2">
                            <Button variant="outline" size="sm" onClick={() => { say("", null); setCreating(true); }} data-testid="new-folder">
                                <FolderPlus aria-hidden /> New folder
                            </Button>
                            <Button variant="outline" size="sm" onClick={() => folderInput.current?.click()} data-testid="upload-folder">
                                <FolderUp aria-hidden /> Upload folder
                            </Button>
                            <Button size="sm" onClick={() => filesInput.current?.click()} data-testid="upload-files">
                                <UploadIcon aria-hidden /> Upload files
                            </Button>
                        </span>
                    )}
                </div>
                <div className="flex min-h-0 flex-1">
                    <aside className="hidden w-56 shrink-0 overflow-y-auto border-r p-2 md:block">
                        <FolderTree
                            account={account}
                            mine={mine}
                            tree={files.tree}
                            path={host ? "" : path}
                            onGo={(to) => { setAt(null); files.go(account, to); }}
                            onMoveRow={moveRow}
                            onDropFiles={dropFiles}
                        />
                        {mine && mineAt.length > 0 && <HostPlaces hosts={mineAt} at={at} onGo={setAt} />}
                    </aside>
                    {host && hosts ? (
                        <HostView plugin={hosts.plugin} reach={hosts.reach} host={host} onSave={(parts, name) => save(parts, "", name)} />
                    ) : (
                    <section
                        className={cn("flex min-w-0 flex-1 flex-col", over && "bg-primary/5")}
                        data-testid="drop-target"
                        onDragOver={listDrag}
                        onDragLeave={() => setOver(false)}
                        onDrop={(event) => {
                            if (!mine || !fromOutside(event.dataTransfer)) return;
                            event.preventDefault();
                            setOver(false);
                            dropFiles(event.dataTransfer, null);
                        }}
                    >
                        {opened.site && (
                            <SiteBanner
                                account={account}
                                mine={mine}
                                location={window.location}
                                kept={opened.site_kept}
                                shown={opened.site_shown}
                                publishing={files.publishing}
                                note={files.siteNote}
                                onPublish={() => void files.publishSite()}
                                onContinue={files.proceed}
                            />
                        )}
                        <FileList
                            path={path}
                            mine={mine}
                            entries={entries}
                            notes={notes}
                            renaming={renaming}
                            creating={creating}
                            onOpen={onOpen}
                            onAction={onAction}
                            onName={onName}
                            onNameCancel={() => { setRenaming(null); setCreating(false); say("", null); }}
                            onMoveRow={moveRow}
                            onDropFiles={dropFiles}
                        />
                        {entries.length === 0 && !creating && (
                            <p className="text-muted-foreground px-4 py-6 text-sm" data-testid="empty">
                                {!mine
                                    ? "This folder is empty."
                                    : path === "/"
                                      ? 'Nothing here yet. Upload files or make a folder. A folder named "site" keeps the files of your website.'
                                      : "This folder is empty."}
                            </p>
                        )}
                        {mine && (
                            <p
                                className={cn(
                                    "text-muted-foreground m-4 rounded-lg border border-dashed px-4 py-6 text-center text-sm",
                                    over && "border-primary text-foreground",
                                )}
                            >
                                Drop files or folders here to add them to {quoted(path, true, account)}
                            </p>
                        )}
                        {/* The apps that keep files for the user (`apps/<app>/` of these files): only for the one
                            signed in, with their own files. */}
                        {mine && user && <AppsSection plugin={plugin} user={user} />}
                    </section>
                    )}
                </div>
                {mine && (
                    <UploadsStrip
                        rows={strip}
                        waiting={files.waiting}
                        onContinue={(row) => {
                            if (row.held) void files.resume(row.upload);
                            else {
                                again.current = row;
                                againInput.current?.click();
                            }
                        }}
                        onCancel={(row) => void files.stop(row.upload.id)}
                        onHide={files.hide}
                        onRetry={(tree) => void files.retry(tree)}
                    />
                )}
            </>
        );
    };

    return (
        <div className="bg-background text-foreground flex min-h-svh flex-col">
            {/* NO HEADER IN THE DOCK ("one bar": Supervisor/DOCK-APPS.md, 3). This strip holds the app's name (a press on
                it goes to the top of the account's files, which the list's own "Your files" does too), the account
                and its menu: the dock's bar shows all three, so the whole strip is hidden there (`data-dock-hide`,
                the library's own rule) and kept at Files' own address. */}
            <header data-dock-hide className="flex h-14 shrink-0 items-center gap-3 border-b px-4">
                <h1 className="text-base font-semibold">
                    <button type="button" onClick={() => (user ? files.go(user, "/") : undefined)}>Files</button>
                </h1>
                <span className="ml-auto" />
                {user ? (
                    <>
                        <span className="text-muted-foreground text-sm" data-testid="whoami">{user}</span>
                        <AccountMenu />
                    </>
                ) : user === "" ? (
                    <Button size="sm" variant="outline" onClick={() => signIn()} data-testid="header-sign-in">
                        Sign in
                    </Button>
                ) : null}
            </header>
            {behind && (
                <p role="status" className="bg-amber-500/15 px-4 py-2 text-sm" data-testid="behind">
                    What is shown may be behind: {files.status.reason || "the connection is being made again"}.
                </p>
            )}
            <main className="flex min-h-0 flex-1 flex-col">{body()}</main>

            <input ref={filesInput} type="file" multiple hidden data-testid="files-input" aria-label="Files to upload"
                onChange={(event) => { review(pickedOfFiles(event.target.files ?? []), path); event.target.value = ""; }} />
            <input ref={folderInput} type="file" hidden data-testid="folder-input" aria-label="Folder to upload"
                {...({ webkitdirectory: "" } as object)}
                onChange={(event) => { review(pickedOfFiles(event.target.files ?? []), path); event.target.value = ""; }} />
            <input ref={againInput} type="file" hidden data-testid="again-input" aria-label="The file to continue with"
                onChange={(event) => {
                    const file = event.target.files?.[0];
                    const row = again.current;
                    event.target.value = "";
                    if (file && row) void files.resume(row.upload, file);
                }} />

            <Dialog open={!!pending} onOpenChange={(open) => !open && setPending(null)}>
                <DialogContent data-testid="upload-dialog">
                    {pending && (
                        <>
                            <DialogHeader>
                                <DialogTitle>{uploadTitle({ files: summaryFiles, folder: oneFolder, target })}</DialogTitle>
                                <DialogDescription className="sr-only">What will be stored, and what it costs.</DialogDescription>
                            </DialogHeader>
                            <UploadSummary
                                target={target}
                                files={summaryFiles}
                                folder={oneFolder}
                                tier={pending.tier}
                                onTier={(tier) => setPending((was) => (was ? { ...was, tier } : was))}
                                replace={pending.replace}
                                onReplace={oneFolder ? (replace) => setPending((was) => (was ? { ...was, replace } : was)) : undefined}
                                read={prepared?.read}
                                cost={prepared?.cost}
                                stored={prepared?.cost ? prepared.begun.reduce((sum, one) => sum + (one.stored ?? one.size), 0) : undefined}
                                fault={pending.fault}
                                error={prepared?.error}
                            />
                            <DialogFooter>
                                <Button variant="outline" onClick={() => setPending(null)}>Cancel</Button>
                                <Button onClick={upload} disabled={!prepared?.cost} data-testid="confirm-upload">Upload</Button>
                            </DialogFooter>
                        </>
                    )}
                </DialogContent>
            </Dialog>

            <Dialog open={!!unpinning} onOpenChange={(open) => !open && setUnpinning(null)}>
                <DialogContent data-testid="unpin-dialog">
                    {unpinning && (
                        <>
                            <DialogHeader>
                                <DialogTitle>{unpinTitle(unpinning.entry.name)}</DialogTitle>
                                <DialogDescription className="sr-only">What leaves your files, and what comes back.</DialogDescription>
                            </DialogHeader>
                            <UnpinSummary name={unpinning.entry.name} kind={unpinning.entry.kind} cost={unpinning.cost} error={unpinning.error} />
                            <DialogFooter>
                                <Button variant="outline" onClick={() => setUnpinning(null)}>Keep</Button>
                                <Button
                                    variant="destructive"
                                    data-testid="confirm-unpin"
                                    disabled={!unpinning.cost || unpinning.busy}
                                    onClick={() => {
                                        const { entry } = unpinning;
                                        setUnpinning((was) => (was ? { ...was, busy: true, error: null } : was));
                                        plugin.call("unpin", { path: join(path, entry.name) }).then(
                                            () => setUnpinning(null),
                                            (error) => setUnpinning((was) => (was ? { ...was, busy: false, error: why(error) } : was)),
                                        );
                                    }}
                                >
                                    Unpin
                                </Button>
                            </DialogFooter>
                        </>
                    )}
                </DialogContent>
            </Dialog>

            <Dialog open={!!moving} onOpenChange={(open) => !open && setMoving(null)}>
                <DialogContent data-testid="move-dialog">
                    {moving && (
                        <>
                            <DialogHeader>
                                <DialogTitle>Move &quot;{moving.entry.name}&quot; to…</DialogTitle>
                                <DialogDescription>Choose a folder. Open a folder once and it is listed here.</DialogDescription>
                            </DialogHeader>
                            <ul className="max-h-64 space-y-1 overflow-y-auto text-sm" aria-label="Folders">
                                {known
                                    .filter((folder) => folder !== path && !within(folder, join(path, moving.entry.name)))
                                    .map((folder) => (
                                        <li key={folder}>
                                            <button
                                                type="button"
                                                data-testid="move-target"
                                                data-path={folder}
                                                className="hover:bg-muted focus-visible:ring-ring/50 w-full rounded-md px-3 py-1.5 text-left outline-none focus-visible:ring-2"
                                                onClick={() => {
                                                    const { entry } = moving;
                                                    moveInto(plugin, join(path, entry.name), folder).then(
                                                        () => setMoving(null),
                                                        (error) => setMoving((was) => (was ? { ...was, error: why(error) } : was)),
                                                    );
                                                }}
                                            >
                                                {folder === "/" ? "Your files" : `Your files${folder.replace(/\//g, " / ")}`}
                                            </button>
                                        </li>
                                    ))}
                            </ul>
                            {moving.error && <p role="alert" className="text-destructive text-sm">{moving.error}</p>}
                            <DialogFooter>
                                <Button variant="outline" onClick={() => setMoving(null)}>Cancel</Button>
                            </DialogFooter>
                        </>
                    )}
                </DialogContent>
            </Dialog>
        </div>
    );
};
