import { useQueries, useQuery } from "@tanstack/react-query";
import { ChevronDown, ChevronRight, Folder, FolderPlus, Laptop, Play, Upload, Wrench } from "lucide-react";
import { useMemo, useRef, useState } from "react";

import { type Viewed, Viewer } from "@/components/viewer";

import {
    type Entry,
    type Job,
    getHome,
    getJobs,
    useHome,
    useJobs,
    useListing,
    useProvider,
    useUsage,
} from "@/hooks/use-home";
import { type Tree, canCompile, compile, isServiceSource, openToolbox, run } from "@/lib/build";
import { type Difference, differences, isNode, parseNode } from "@/lib/dag";
import { addFiles, newFolder, removeEntry, saveToHome } from "@/lib/home";
import { type LocalFile, type LocalSession, compileHere } from "@/lib/local/session";
import QueryKey from "@/lib/query-keys";
import { fetchBlock, fetchFile, jobReport } from "@/lib/store";
import { formatBytes, formatDate, formatRunTime, formatStorageTime } from "@/lib/units";

import { PageContainer } from "@shared/components/page-container";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import { callPluginFunction, ipfs } from "@shared/lib/plugins";
import { queryClient } from "@shared/lib/query-client";
import { cn } from "@shared/lib/utils";
import { Badge } from "@shared/shadcn/ui/badge";
import { Button } from "@shared/shadcn/ui/button";
import { Card, CardContent } from "@shared/shadcn/ui/card";
import { Input } from "@shared/shadcn/ui/input";
import { Progress } from "@shared/shadcn/ui/progress";
import { toast } from "@shared/shadcn/ui/sonner";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@shared/shadcn/ui/table";

const refresh = (account: string) => {
    queryClient.invalidateQueries({ queryKey: QueryKey.home(account) });
    queryClient.invalidateQueries({ queryKey: QueryKey.usage(account) });
    queryClient.invalidateQueries({ queryKey: QueryKey.jobs(account) });
};

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

const JOB_STATE = ["Waiting", "Complete", "Failed", "Cancelled"];

/** The bytes of a file, from what a link to it carries. */
const fileBytes = async (cid: string, linked: number) =>
    isNode(cid) ? (parseNode(await fetchBlock(cid)).fileSize ?? linked) : linked;

/** What a finished job made: the files that differ between its input and its output. */
const outputsOf = (job: Job) => ({
    queryKey: ["outputs", job.id, job.outputRoot],
    queryFn: async (): Promise<(Difference & { bytes: number })[]> => {
        const changed = await differences(job.root, job.outputRoot, fetchBlock);
        return Promise.all(
            changed
                .filter((d) => d.change !== "removed")
                .map(async (d) => ({ ...d, bytes: await fileBytes(d.cid, d.size) })),
        );
    },
    enabled: job.state === 1 && !!job.outputRoot,
    staleTime: Infinity,
});

interface Actions {
    busy: boolean;
    view: (file: Viewed) => void;
    save: (files: Difference[]) => void;
    run: (job: Job, file: Difference) => void;
    drop: (job: Job) => void;
}

const JobRow = ({ job, open, toggle, act }: { job: Job; open: boolean; toggle: () => void; act: Actions }) => {
    const { data: report } = useQuery({
        queryKey: QueryKey.console(job.id),
        queryFn: () => jobReport(job.id),
        enabled: open,
    });
    const { data: outputs } = useQuery(outputsOf(job));
    return (
        <>
            <TableRow className="cursor-pointer" onClick={toggle} data-testid={`job-${job.id}`}>
                <TableCell className="whitespace-nowrap">
                    {open ? (
                        <ChevronDown className="mr-1 inline h-3 w-3" />
                    ) : (
                        <ChevronRight className="mr-1 inline h-3 w-3" />
                    )}
                    {job.id}
                </TableCell>
                <TableCell className="max-w-96 truncate font-mono text-xs">
                    {job.args.join(" ")}
                </TableCell>
                <TableCell>
                    <Badge variant={job.state === 1 ? "secondary" : "outline"}>
                        {job.state === 2 ? job.status : (JOB_STATE[job.state] ?? "?")}
                    </Badge>
                    {job.state === 1 && job.exitCode !== 0 ? (
                        <span className="text-muted-foreground pl-2 text-xs">exit {job.exitCode}</span>
                    ) : null}
                </TableCell>
                <TableCell className="whitespace-nowrap">
                    {outputs?.length ? `${outputs.length} ${outputs.length === 1 ? "file" : "files"}` : ""}
                </TableCell>
                <TableCell className="whitespace-nowrap">
                    {job.state === 0 ? "" : formatRunTime(job.runMs)}
                </TableCell>
            </TableRow>
            {open ? (
                <TableRow>
                    <TableCell colSpan={5} className="bg-muted/40 space-y-3">
                        {outputs?.length ? (
                            <div data-testid={`outputs-${job.id}`}>
                                <div className="mb-1 flex items-center justify-between">
                                    <span className="text-xs font-medium">
                                        Made by this job, and kept with it
                                    </span>
                                    {outputs.length > 1 ? (
                                        <Button
                                            variant="ghost"
                                            size="sm"
                                            disabled={act.busy}
                                            onClick={() => act.save(outputs)}
                                        >
                                            Save all to home
                                        </Button>
                                    ) : null}
                                </div>
                                {outputs.map((file) => {
                                    const name = file.path[file.path.length - 1]!;
                                    return (
                                        <div
                                            key={file.path.join("/")}
                                            className="flex items-center justify-between gap-2 text-sm"
                                        >
                                            <span className="truncate font-mono text-xs">
                                                {file.path.join("/")}
                                                <span className="text-muted-foreground pl-2">
                                                    {formatBytes(file.bytes)}
                                                </span>
                                            </span>
                                            <span className="whitespace-nowrap">
                                                {name.endsWith(".wasm") ? (
                                                    <Button
                                                        variant="ghost"
                                                        size="sm"
                                                        disabled={act.busy}
                                                        onClick={() => act.run(job, file)}
                                                    >
                                                        <Play className="mr-1 h-3 w-3" /> Run
                                                    </Button>
                                                ) : null}
                                                <Button
                                                    variant="ghost"
                                                    size="sm"
                                                    onClick={() =>
                                                        act.view({
                                                            name,
                                                            cid: file.cid,
                                                            bytes: file.bytes,
                                                            from: `made by job ${job.id}`,
                                                        })
                                                    }
                                                >
                                                    View
                                                </Button>
                                                <Button
                                                    variant="ghost"
                                                    size="sm"
                                                    disabled={act.busy}
                                                    onClick={() => act.save([file])}
                                                >
                                                    Save to home
                                                </Button>
                                            </span>
                                        </div>
                                    );
                                })}
                            </div>
                        ) : job.state === 1 ? (
                            <div className="text-muted-foreground text-xs">This job made no files.</div>
                        ) : null}
                        <pre
                            className="max-h-64 overflow-auto whitespace-pre-wrap text-xs"
                            data-testid={`console-${job.id}`}
                        >
                            {report ? report.console || "(no output)" : "…"}
                        </pre>
                        <div className="flex items-center justify-between gap-4">
                            <span className="text-muted-foreground break-all text-xs">
                                job {job.jobHash.slice(0, 16)}…
                                {job.resultHash ? ` · result ${job.resultHash.slice(0, 16)}…` : ""}
                                {` · run by ${job.provider}`}
                            </span>
                            {job.state !== 0 ? (
                                <Button
                                    variant="ghost"
                                    size="sm"
                                    disabled={act.busy}
                                    title="Drops the job and its hold on its input and output. Files saved to your home stay."
                                    onClick={() => act.drop(job)}
                                >
                                    Delete job
                                </Button>
                            ) : null}
                        </div>
                    </TableCell>
                </TableRow>
            ) : null}
        </>
    );
};

export const Files = () => {
    const { data: account } = useCurrentUser();
    const { data: home } = useHome(account);
    const { data: usage } = useUsage(account);
    const { data: jobs } = useJobs(account);
    const { data: provider } = useProvider(account);
    const [path, setPath] = useState<string[]>([]);
    const { data: entries, error } = useListing(home?.root, path);
    const { data: tools } = useQuery({
        queryKey: ["toolbox", provider?.tools],
        queryFn: () => openToolbox(provider!.account, provider!.tools, provider!.toolsSize),
        enabled: !!provider?.tools,
        staleTime: Infinity,
    });

    // Which job made a file: the job's record is the evidence, so it is
    // known for as long as the job is kept.
    const made = useQueries({ queries: (jobs ?? []).map(outputsOf) });
    const madeBy = useMemo(() => {
        const by = new Map<string, number>();
        (jobs ?? []).forEach((job, i) => {
            for (const file of made[i]?.data ?? []) if (!by.has(file.cid)) by.set(file.cid, job.id);
        });
        return by;
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [jobs, made.map((m) => m.dataUpdatedAt).join()]);

    const [busy, setBusy] = useState<string | null>(null);
    const [log, setLog] = useState<string[]>([]);
    const [sending, setSending] = useState<{ name: string; done: number; size: number } | null>(null);
    const [over, setOver] = useState(false);
    const [viewing, setViewing] = useState<(Viewed & { editable?: boolean }) | null>(null);
    const [openJob, setOpenJob] = useState<number | null>(null);
    const [naming, setNaming] = useState<string | null>(null);
    const picker = useRef<HTMLInputElement>(null);
    // What a build in this browser made. It exists only here until saved.
    const [local, setLocal] = useState<LocalFile[]>([]);
    const session = useRef<LocalSession | null>(null);

    const say = (line: string) => setLog((now) => [...now.slice(-200), line]);

    /** Does one thing at a time, reporting what went wrong. */
    const doing = async (what: string, work: () => Promise<void>, quiet = false) => {
        if (!account || busy) return;
        setBusy(what);
        if (!quiet) setLog([]);
        try {
            await work();
        } catch (e) {
            console.error(e);
            say(message(e));
            toast.error(message(e).split("\n")[0]);
        } finally {
            setSending(null);
            setBusy(null);
            refresh(account);
        }
    };

    /** The directory a finished job left, as the chain holds it. */
    const outputTree = async (id: number): Promise<Tree> => {
        const job = (await getJobs(account!)).find((j) => j.id === id);
        if (!job) throw new Error(`job ${id} is not on chain`);
        return { root: job.outputRoot, size: job.outputSize };
    };

    const add = (files: File[]) =>
        files.length
            ? doing(
                  "Adding files",
                  async () => {
                      await addFiles(account!, path, files, (name, done, size) =>
                          setSending({ name, done, size }),
                      );
                      toast.success(files.length === 1 ? "1 file added" : `${files.length} files added`);
                  },
                  true,
              )
            : undefined;

    /** Whether a source file is a psibase service, which the tools offered can build. */
    const asService = async (entry: Entry) => {
        if (!/\.(cpp|cc|cxx)$/.test(entry.name) || entry.bytes > 1024 * 1024) return false;
        if (!isServiceSource(entry.name, await (await fetchFile(entry.cid)).text())) return false;
        if (!tools!.serviceSdk)
            throw new Error("this is a psibase service, and the provider does not offer the service SDK");
        return true;
    };

    const build = (entry: Entry) =>
        doing(`Building ${entry.name}`, async () => {
            const built = await compile(
                account!,
                tools!,
                await getHome(account!),
                [...path, entry.name],
                outputTree,
                say,
                await asService(entry),
            );
            say(`Done: ${built.program} is with job ${built.job}`);
            setOpenJob(built.job);
            toast.success(`Built ${built.program}`);
        });

    const buildHere = (entry: Entry) =>
        doing(`Building ${entry.name} in this browser`, async () => {
            const started = performance.now();
            const reuse = session.current;
            session.current = null;
            const built = await compileHere(
                tools!,
                (await getHome(account!)).root,
                [...path, entry.name],
                say,
                reuse,
                await asService(entry),
            );
            session.current = built.session;
            setLocal((now) => [
                ...now.filter((f) => !built.files.some((b) => b.path === f.path)),
                ...built.files,
            ]);
            say(
                `Done in ${((performance.now() - started) / 1000).toFixed(1)} s: ${built.program} is in this browser only`,
            );
        });

    const runHere = (file: LocalFile) =>
        doing(`Running ${file.path} in this browser`, async () => {
            if (!session.current) throw new Error("build it again first: the browser's copy of the folder is gone");
            const name = file.path.split("/").pop()!;
            const ran = await session.current.run({ path: file.path }, [name], say);
            say(`Output of ${name}, run in this browser (${ran.ms.toFixed(0)} ms):`);
            say(ran.console || "(no output)");
        });

    const uploadLocal = (file: LocalFile) =>
        doing(
            `Saving ${file.path} to home`,
            async () => {
                const parts = file.path.split("/");
                const name = parts.pop()!;
                await addFiles(account!, parts, [new File([file.bytes as BlobPart], name)], (what, done, size) =>
                    setSending({ name: what, done, size }),
                );
                setLocal((now) => now.filter((f) => f.path !== file.path));
                toast.success(`Saved ${name} to home`);
            },
            true,
        );

    const start = (tree: Tree, program: { name: string; cid: string; size: number }) =>
        doing(`Running ${program.name}`, async () => {
            const report = await run(account!, provider!.account, tree, program, [], say);
            say(`Output of ${program.name}:`);
            say(report.console || "(no output)");
            setOpenJob(report.id);
        });

    const act: Actions = {
        busy: !!busy,
        view: (file) => setViewing(file),
        save: (files) =>
            void doing(
                "Saving to home",
                async () => {
                    await saveToHome(account!, files);
                    toast.success(files.length === 1 ? "Saved to home" : `${files.length} files saved to home`);
                },
                true,
            ),
        run: (job, file) =>
            void start(
                { root: job.outputRoot, size: job.outputSize },
                { name: file.path[file.path.length - 1]!, cid: file.cid, size: file.size },
            ),
        drop: (job) =>
            void doing(
                `Deleting job ${job.id}`,
                async () => {
                    await callPluginFunction(ipfs.api.release, [BigInt(job.id)]);
                    setOpenJob(null);
                },
                true,
            ),
    };

    return (
        <PageContainer className="space-y-6">
            <div className="grid gap-4 sm:grid-cols-3">
                <Card>
                    <CardContent className="pt-6">
                        <div className="text-muted-foreground text-sm">Storage now</div>
                        <div className="text-2xl font-semibold" data-testid="storage-now">
                            {formatBytes(usage?.bytes ?? 0)}
                        </div>
                        <div className="text-muted-foreground text-sm">in your home</div>
                    </CardContent>
                </Card>
                <Card>
                    <CardContent className="pt-6">
                        <div className="text-muted-foreground text-sm">Storage used so far</div>
                        <div
                            className="text-2xl font-semibold"
                            data-testid="storage-time"
                            title="Storage multiplied by the time it was kept. One GB-month is one gigabyte kept for 30 days."
                        >
                            {formatStorageTime(usage?.kbSeconds ?? 0)}
                        </div>
                        <div className="text-muted-foreground text-sm">
                            {usage ? `since ${formatDate(usage.since)}` : "nothing kept yet"}
                        </div>
                    </CardContent>
                </Card>
                <Card>
                    <CardContent className="pt-6">
                        <div
                            className="text-muted-foreground text-sm"
                            title="The time your commands themselves ran, as the provider measured it, capped by each job's budget. Waiting for transactions is not counted."
                        >
                            Run time billed
                        </div>
                        <div className="text-2xl font-semibold" data-testid="run-time">
                            {formatRunTime(usage?.runMs ?? 0)}
                        </div>
                        <div className="text-muted-foreground text-sm">
                            in {usage?.jobs ?? 0} {usage?.jobs === 1 ? "job" : "jobs"}
                            {provider ? `, run by ${provider.account}` : ""}
                        </div>
                    </CardContent>
                </Card>
            </div>

            <div
                className={cn(
                    "rounded-lg border border-dashed p-4 transition-colors",
                    over && "border-primary bg-muted",
                )}
                onDragOver={(e) => {
                    e.preventDefault();
                    setOver(true);
                }}
                onDragLeave={() => setOver(false)}
                onDrop={(e) => {
                    e.preventDefault();
                    setOver(false);
                    void add(Array.from(e.dataTransfer.files));
                }}
            >
                <input
                    ref={picker}
                    id="file-picker"
                    type="file"
                    multiple
                    disabled={!account || !home}
                    className="hidden"
                    onChange={(e) => {
                        void add(Array.from(e.target.files ?? []));
                        e.target.value = "";
                    }}
                />
                <div className="flex items-center justify-between gap-4">
                    <nav className="flex flex-wrap items-center gap-1 text-sm" data-testid="path">
                        <button className="font-medium hover:underline" onClick={() => setPath([])}>
                            {account ?? "home"}
                        </button>
                        {path.map((name, i) => (
                            <span key={i} className="flex items-center gap-1">
                                <ChevronRight className="text-muted-foreground h-3 w-3" />
                                <button
                                    className="hover:underline"
                                    onClick={() => setPath(path.slice(0, i + 1))}
                                >
                                    {name}
                                </button>
                            </span>
                        ))}
                    </nav>
                    <div className="flex items-center gap-2">
                        {naming !== null ? (
                            <form
                                className="flex items-center gap-2"
                                onSubmit={(e) => {
                                    e.preventDefault();
                                    const name = naming.trim();
                                    setNaming(null);
                                    void doing(`Making folder ${name}`, () => newFolder(account!, path, name), true);
                                }}
                            >
                                <Input
                                    id="folder-name"
                                    autoFocus
                                    className="h-8 w-40"
                                    placeholder="Folder name"
                                    value={naming}
                                    onChange={(e) => setNaming(e.target.value)}
                                    onKeyDown={(e) => e.key === "Escape" && setNaming(null)}
                                />
                                <Button size="sm" type="submit" disabled={!naming.trim()}>
                                    Create
                                </Button>
                            </form>
                        ) : (
                            <Button
                                size="sm"
                                variant="secondary"
                                disabled={!account || !home || !!busy}
                                onClick={() => setNaming("")}
                            >
                                <FolderPlus className="mr-2 h-4 w-4" /> New folder
                            </Button>
                        )}
                        <Button
                            size="sm"
                            disabled={!account || !home || !!busy}
                            onClick={() => picker.current?.click()}
                        >
                            <Upload className="mr-2 h-4 w-4" /> Add files
                        </Button>
                    </div>
                </div>
                {sending ? (
                    <div className="mt-3 text-sm" data-testid="upload-progress">
                        <div className="flex justify-between">
                            <span className="truncate">{sending.name}</span>
                            <span className="text-muted-foreground pl-4">
                                {Math.floor((100 * sending.done) / Math.max(sending.size, 1))}%
                            </span>
                        </div>
                        <Progress value={(100 * sending.done) / Math.max(sending.size, 1)} />
                    </div>
                ) : null}

                {error ? (
                    <p className="text-destructive mt-4 text-center text-sm">
                        This folder could not be read: {error.message}
                    </p>
                ) : !entries ? null : entries.length === 0 ? (
                    <p className="text-muted-foreground mt-4 text-center text-sm">
                        {path.length ? "This folder is empty." : "Your home is empty. Drop files here."}
                    </p>
                ) : (
                    <Table className="mt-2">
                        <TableHeader>
                            <TableRow>
                                <TableHead>Name</TableHead>
                                <TableHead>Size</TableHead>
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {entries.map((entry) => (
                                <TableRow key={entry.name}>
                                    <TableCell className="font-medium">
                                        {entry.directory ? (
                                            <button
                                                className="flex items-center gap-2 hover:underline"
                                                onClick={() => setPath([...path, entry.name])}
                                            >
                                                <Folder className="h-4 w-4" /> {entry.name}
                                            </button>
                                        ) : (
                                            <button
                                                className="hover:underline"
                                                onClick={() =>
                                                    setViewing({
                                                        name: entry.name,
                                                        cid: entry.cid,
                                                        bytes: entry.bytes,
                                                        from: madeBy.has(entry.cid)
                                                            ? `made by job ${madeBy.get(entry.cid)}`
                                                            : "in your home",
                                                        editable: true,
                                                    })
                                                }
                                            >
                                                {entry.name}
                                            </button>
                                        )}
                                        {madeBy.has(entry.cid) ? (
                                            <Badge
                                                variant="outline"
                                                className="ml-2 cursor-pointer"
                                                title="This file is the output of a job you still keep. Click to see the job."
                                                onClick={() => setOpenJob(madeBy.get(entry.cid)!)}
                                            >
                                                job {madeBy.get(entry.cid)}
                                            </Badge>
                                        ) : null}
                                    </TableCell>
                                    <TableCell className="whitespace-nowrap">
                                        {formatBytes(entry.bytes)}
                                    </TableCell>
                                    <TableCell className="whitespace-nowrap text-right">
                                        {!entry.directory && canCompile(entry.name, tools) ? (
                                            <>
                                                <Button
                                                    variant="ghost"
                                                    size="sm"
                                                    disabled={!!busy}
                                                    title="Runs the compiler in this browser. Nothing is reserved, billed or stored until you save the result."
                                                    onClick={() => void buildHere(entry)}
                                                >
                                                    <Laptop className="mr-1 h-3 w-3" /> Compile here
                                                </Button>
                                                <Button
                                                    variant="ghost"
                                                    size="sm"
                                                    disabled={!!busy}
                                                    title="Reserves jobs with the provider, which runs the compiler and posts the result."
                                                    onClick={() => void build(entry)}
                                                >
                                                    <Wrench className="mr-1 h-3 w-3" /> Compile
                                                </Button>
                                            </>
                                        ) : null}
                                        {!entry.directory && entry.name.endsWith(".wasm") && provider && home ? (
                                            <Button
                                                variant="ghost"
                                                size="sm"
                                                disabled={!!busy}
                                                onClick={() => void start(home, entry)}
                                            >
                                                <Play className="mr-1 h-3 w-3" /> Run
                                            </Button>
                                        ) : null}
                                        <Button
                                            variant="ghost"
                                            size="sm"
                                            disabled={!!busy}
                                            onClick={() =>
                                                void doing(
                                                    `Removing ${entry.name}`,
                                                    async () => {
                                                        await removeEntry(account!, path, entry.name);
                                                    },
                                                    true,
                                                )
                                            }
                                        >
                                            Remove
                                        </Button>
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                )}
            </div>

            {local.length ? (
                <Card data-testid="local-files">
                    <CardContent className="space-y-1 pt-6">
                        <div className="text-sm font-medium">Built in this browser</div>
                        <div className="text-muted-foreground mb-2 text-xs">
                            These files exist only in this page. Nothing was reserved or billed for them, and
                            closing the page loses them.
                        </div>
                        {local.map((file) => (
                            <div key={file.path} className="flex items-center justify-between gap-2 text-sm">
                                <span className="truncate font-mono text-xs">
                                    {file.path}
                                    <span className="text-muted-foreground pl-2">
                                        {formatBytes(file.bytes.length)}
                                    </span>
                                </span>
                                <span className="whitespace-nowrap">
                                    {file.path.endsWith(".wasm") ? (
                                        <Button variant="ghost" size="sm" disabled={!!busy} onClick={() => void runHere(file)}>
                                            <Play className="mr-1 h-3 w-3" /> Run here
                                        </Button>
                                    ) : null}
                                    <Button variant="ghost" size="sm" disabled={!!busy} onClick={() => void uploadLocal(file)}>
                                        <Upload className="mr-1 h-3 w-3" /> Save to home
                                    </Button>
                                    <Button
                                        variant="ghost"
                                        size="sm"
                                        onClick={() => setLocal((now) => now.filter((f) => f.path !== file.path))}
                                    >
                                        Discard
                                    </Button>
                                </span>
                            </div>
                        ))}
                    </CardContent>
                </Card>
            ) : null}

            {busy || log.length ? (
                <Card>
                    <CardContent className="pt-6">
                        <div className="mb-2 text-sm font-medium" data-testid="activity">
                            {busy ?? "Last activity"}
                        </div>
                        <pre
                            className="max-h-64 overflow-auto whitespace-pre-wrap text-xs"
                            data-testid="activity-log"
                        >
                            {log.join("\n")}
                        </pre>
                    </CardContent>
                </Card>
            ) : null}

            {jobs && jobs.length ? (
                <div>
                    <h2 className="mb-2 text-sm font-medium">Jobs</h2>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>#</TableHead>
                                <TableHead>Command</TableHead>
                                <TableHead>Result</TableHead>
                                <TableHead>Made</TableHead>
                                <TableHead title="The time the command itself ran. Waiting for transactions is not counted.">
                                    Billed
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {jobs.map((job) => (
                                <JobRow
                                    key={job.id}
                                    job={job}
                                    open={openJob === job.id}
                                    toggle={() => setOpenJob(openJob === job.id ? null : job.id)}
                                    act={act}
                                />
                            ))}
                        </TableBody>
                    </Table>
                </div>
            ) : null}

            <Viewer
                file={viewing}
                onClose={() => setViewing(null)}
                onSave={
                    viewing?.editable
                        ? async (text) => {
                              const name = viewing.name;
                              await doing(
                                  `Saving ${name}`,
                                  async () => {
                                      await addFiles(
                                          account!,
                                          path,
                                          [new File([text], name)],
                                          (what, done, size) => setSending({ name: what, done, size }),
                                      );
                                      toast.success(`Saved ${name}`);
                                  },
                                  true,
                              );
                          }
                        : undefined
                }
            />
        </PageContainer>
    );
};
