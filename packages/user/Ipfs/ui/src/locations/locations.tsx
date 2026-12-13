// THE LOCATIONS VIEW: the places a person's files are kept (this device, the network, each of their hosts, and
// any place by content id), what is in each, and upload, copy and move between them. No header of its own: in
// the dock the bar above is the dock's. On a desk the places are a list at the side; on a phone they are the
// first screen and a place is the second. Everything shown comes through src/data.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, CircleAlert, File as FileIcon, Folder, Lock, LockOpen, Pause, Play, Plus, Upload, X } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";

import { type FileRow, type Location, NoRoom, type Transfer, data } from "@/data";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

import { go, useRoute } from "./route";
import { AppSpaceSheet, FileSheet, PlaceIcon, SendSheet, SpaceSheet, useTrust } from "./sheets";
import { about, ago, chip, networkWords, room, secrecy, size, usable, why } from "./words";

const tall = "narrow:h-11 narrow:px-4";
const warn = "text-amber-700 dark:text-amber-400";
const place = (id: string) => `/at/${id}`;

const useLocations = () => useQuery({ queryKey: ["locations"], queryFn: () => data.locations() });

const useTransfers = (): Transfer[] => {
    const client = useQueryClient();
    const [transfers, setTransfers] = useState<Transfer[]>([]);
    useEffect(() => {
        void data.transfers().then(setTransfers);
        return data.onTransfers((now) => {
            setTransfers(now);
            // What is at a place changes as a transfer ends.
            if (now.some((t) => t.state === "done")) void client.invalidateQueries({ queryKey: ["files"] });
        });
    }, [client]);
    return transfers;
};

const Failed = ({ error, again }: { error: unknown; again: () => void }) => (
    <div role="alert" className="border-destructive/50 mx-auto mt-10 max-w-md rounded-2xl border p-5 text-center">
        <CircleAlert className="text-destructive mx-auto mb-2 size-6" />
        <p className="mb-3">{why(error)}</p>
        <Button variant="outline" size="lg" className={tall} onClick={again}>
            Try again
        </Button>
    </div>
);

const Note = ({ children, tone = "plain" }: { children: ReactNode; tone?: "plain" | "warn" }) => (
    <div role="status" className={cn("mx-5 mt-3 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-xl p-3 text-sm narrow:mx-4", tone === "warn" ? "border border-amber-600/60" : "bg-muted text-muted-foreground")}>
        {children}
    </div>
);

/**
 * WHAT "THIS DEVICE" SAYS OF KEEPING, by where the page is open (data.keeping): in the installed app, or where the
 * browser has said it keeps what is here, one quiet line; in a tab of Safari, Safari’s week; in a tab of any other
 * browser, no browser is named. The two warnings end in the way out: Install, which the dock answers (the
 * browser’s own question where it offered one, Home’s how-to where it did not). The page draws no steps.
 */
const DeviceNote = ({ network }: { network: string }) => {
    const client = useQueryClient();
    const keeping = useQuery({ queryKey: ["keeping"], queryFn: () => data.keeping() });
    const [said, setSaid] = useState("");
    const install = useMutation({
        mutationFn: () => data.install(),
        onSuccess: (did) => (setSaid(did.state === "installed" ? `${network} is installed on this device already. Files kept from the app stay.` : ""), client.invalidateQueries({ queryKey: ["keeping"] })),
        onError: (error) => setSaid(why(error)),
    });
    if (!keeping.data) return null;
    const { where, safari, persisted } = keeping.data;
    if (where === "installed" || persisted) return <p className="text-muted-foreground mx-5 mt-3 text-sm narrow:mx-4">Files here are kept on this device only.</p>;
    return (
        <Note tone="warn">
            <span className="min-w-0 flex-1 basis-64">
                {safari
                    ? `Safari removes files kept only on this device after about a week without a visit, unless ${network} is installed as an app.`
                    : `The browser may clear files kept only on this device when space runs low, unless ${network} is installed as an app.`}
                {said && <span className="mt-1 block font-medium">{said}</span>}
            </span>
            <Button variant="outline" size="lg" className={tall} disabled={install.isPending} onClick={() => install.mutate()}>
                Install {network}
            </Button>
        </Note>
    );
};

/** The list of places. */
const Places = ({ places, at, opened }: { places: Location[]; at: string | null; opened: boolean }) => {
    const row = (l: Location) => (
        <button
            key={l.id}
            onClick={() => go(place(l.id))}
            aria-current={l.id === at ? "page" : undefined}
            className={cn("hover:bg-muted flex min-h-11 w-full items-center gap-3 rounded-xl px-3 py-2 text-left", l.id === at && "bg-muted shadow-[inset_3px_0_0_var(--primary)]", // On a phone the list stands alone until a place is opened, so nothing is marked.
                l.id === at && !opened && "narrow:bg-transparent narrow:shadow-none")}
        >
            <PlaceIcon kind={l.kind} className="size-5 flex-none" />
            <span className="min-w-0 flex-1">
                <b className="block truncate font-semibold">{l.title}</b>
                <span className={cn("block truncate text-sm", l.state === "ok" ? "text-muted-foreground" : warn)}>{about(l)}</span>
            </span>
            {l.ms !== null && <span className="text-muted-foreground text-xs whitespace-nowrap">{l.ms} ms</span>}
        </button>
    );
    const head = (words: string) => <h2 className="text-muted-foreground mt-4 mb-1 px-3 text-xs font-semibold tracking-wide uppercase first:mt-0">{words}</h2>;
    const hosts = places.filter((l) => l.kind === "host");
    return (
        <>
            {head("Where your files are")}
            {places.filter((l) => l.kind === "device" || l.kind === "network").map(row)}
            {head("Your hosts")}
            {hosts.map(row)}
            {hosts.length === 0 && <p className="text-muted-foreground px-3 pb-1 text-sm">None yet. A host keeps sealed copies of your files that you can reach from any device.</p>}
            <button onClick={() => window.alert("In the dock this opens the Hosts app.")} className="hover:bg-muted flex min-h-11 w-full items-center gap-3 rounded-xl px-3 py-2 text-left">
                <Plus className="size-5 flex-none" />
                <span>
                    <b className="block font-semibold">Add a host</b>
                    <span className="text-muted-foreground block text-sm">opens Hosts</span>
                </span>
            </button>
            {head("Anywhere")}
            {places.filter((l) => l.kind === "ipfs").map(row)}
        </>
    );
};

/** What is under way, along the bottom of a place. */
const Transfers = ({ transfers, places }: { transfers: Transfer[]; places: Location[] }) => {
    if (!transfers.length) return null;
    const title = (id: string) => places.find((l) => l.id === id)?.title ?? id;
    return (
        <div className="bg-card max-h-[40%] flex-none overflow-auto border-t px-5 py-2 narrow:px-4 narrow:pb-[max(0.5rem,env(safe-area-inset-bottom))]">
            {transfers.map((t) => {
                const verb = t.how === "upload" ? "Uploading" : t.how === "move" ? "Moving" : "Copying";
                const said =
                    t.state === "done"
                        ? `is at ${title(t.to)} (same content id)${t.how === "move" ? " and was deleted from " + title(t.from) : ""}`
                        : t.state === "checking"
                          ? "checking it is the same file…"
                          : t.state === "failed"
                            ? t.words
                            : `${size(t.doneBytes)} of ${size(t.totalBytes)}${t.state === "paused" ? " · paused: it goes on from here" : ""}`;
                return (
                    <div key={t.id} className="py-1.5">
                        <div className="flex items-center gap-2">
                            <span className="min-w-0 flex-1">
                                <b className={cn("block truncate font-semibold", t.state === "done" && "text-emerald-700 dark:text-emerald-400")}>
                                    {t.state === "done" ? `✓ ${t.name}` : `${verb} ${t.name} → ${title(t.to)}`}
                                </b>
                                <span className={cn("block text-sm", t.state === "failed" ? warn : "text-muted-foreground")}>{said}</span>
                            </span>
                            {t.state === "sending" && (
                                <Button variant="ghost" size="icon-lg" className="narrow:size-11" aria-label="Pause" onClick={() => data.pause(t.id)}>
                                    <Pause />
                                </Button>
                            )}
                            {(t.state === "paused" || t.state === "failed") && (
                                <Button variant="outline" size="lg" className={tall} onClick={() => data.resume(t.id)}>
                                    <Play /> {t.state === "failed" ? "Continue" : "Resume"}
                                </Button>
                            )}
                            <Button variant="ghost" size="icon-lg" className="narrow:size-11" aria-label={t.state === "done" ? "Dismiss" : "Cancel"} onClick={() => data.cancel(t.id)}>
                                <X />
                            </Button>
                        </div>
                        {t.state !== "done" && (
                            <div className="bg-muted mt-1 h-1.5 overflow-hidden rounded-full">
                                <div className={cn("h-full rounded-full transition-[width]", t.state === "failed" ? "bg-amber-500" : "bg-primary")} style={{ width: `${(100 * t.doneBytes) / t.totalBytes}%` }} />
                            </div>
                        )}
                    </div>
                );
            })}
        </div>
    );
};

/** By content id: which of the person's own places has it. */
const ById = ({ places, asked }: { places: Location[]; asked: string }) => {
    const [cid, setCid] = useState(asked);
    const found = useQuery({ queryKey: ["find", asked], queryFn: () => data.find(asked), enabled: !!asked });
    return (
        <div className="p-5 narrow:p-4">
            <form
                className="flex flex-wrap gap-2"
                onSubmit={(e) => {
                    e.preventDefault();
                    go(`${place("ipfs")}?cid=${encodeURIComponent(cid.trim())}`);
                }}
            >
                <input aria-label="A content id" className="bg-background h-9 min-w-44 flex-1 rounded-full border px-4 font-mono narrow:h-11" placeholder="bafy… a content id" value={cid} onChange={(e) => setCid(e.target.value)} />
                <Button size="lg" className={tall} disabled={!cid.trim()}>
                    Find it
                </Button>
            </form>
            <div className="mt-6">
                {!asked ? (
                    <p className="text-muted-foreground py-10 text-center">Paste a content id to see which of your places has it.</p>
                ) : found.isPending ? (
                    <Skeleton className="h-24 rounded-2xl" />
                ) : found.isError ? (
                    <Failed error={found.error} again={() => found.refetch()} />
                ) : found.data ? (
                    <div className="bg-card rounded-2xl border p-4">
                        <b className="break-all">{found.data.name}</b> <span className="text-muted-foreground">{size(found.data.size)}</span>
                        <p className="text-muted-foreground font-mono text-sm break-all">{found.data.cid}</p>
                        <p className="mt-2">
                            Kept at{" "}
                            {found.data.at.map((id) => (
                                <span key={id} className="mr-1.5 inline-block rounded-full border px-2 text-sm">
                                    {places.find((l) => l.id === id)?.title ?? id}
                                </span>
                            ))}
                        </p>
                        <div className="mt-3 flex flex-wrap gap-2">
                            <Button size="lg" className={tall} onClick={() => go(place(found.data!.at[0]))}>
                                Show it there
                            </Button>
                        </div>
                    </div>
                ) : (
                    <p className="py-10 text-center">
                        None of your places has <span className="font-mono break-all">{asked}</span>.
                    </p>
                )}
                <p className="text-muted-foreground mt-4 text-sm">A content id names the same bytes wherever they are. It is looked for among your own places only, never on the public IPFS network.</p>
            </div>
        </div>
    );
};

const Row = ({ file, at, places, picked, pick, open, dim }: { file: FileRow; at: Location; places: Location[]; picked: boolean; pick: () => void; open: () => void; dim: boolean }) => (
    <div className={cn("hover:bg-muted/60 grid grid-cols-[2.25rem_minmax(0,1fr)_5.5rem_minmax(0,14rem)] items-center gap-x-2 border-b px-3 py-2 narrow:grid-cols-[2.75rem_minmax(0,1fr)_auto]", dim && "opacity-60")}>
        <label className="grid size-9 place-items-center narrow:size-11">
            <input type="checkbox" className="size-4.5 rounded" checked={picked} onChange={pick} aria-label={`Select ${file.name}`} />
        </label>
        <button onClick={open} className="flex min-h-9 min-w-0 items-center gap-2 text-left">
            {file.folder ? <Folder className="text-muted-foreground size-5 flex-none" /> : <FileIcon className="text-muted-foreground size-5 flex-none" />}
            <span className="truncate">{file.name}</span>
            {chip(file, at) && (
                <span className="text-muted-foreground flex flex-none items-center gap-1 rounded-full border px-1.5 text-xs whitespace-nowrap">
                    {file.sealed ? <Lock className="size-3 text-emerald-600" /> : <LockOpen className="size-3" />} {chip(file, at)}
                </span>
            )}
        </button>
        <span className="text-muted-foreground text-right text-sm whitespace-nowrap">{file.folder ? "folder" : size(file.size)}</span>
        <span className="text-muted-foreground truncate text-sm narrow:col-span-2 narrow:col-start-2">
            {file.alsoAt.length ? (
                <>
                    also at{" "}
                    {file.alsoAt.map((id) => (
                        <span key={id} className="mr-1 inline-block rounded-full border px-1.5 text-xs">
                            {places.find((l) => l.id === id)?.title ?? id}
                        </span>
                    ))}
                </>
            ) : (
                <span className={warn}>only here</span>
            )}
        </span>
    </div>
);

/** One place: how it stands, what is in it, and what can be done there. */
const Pane = ({ at, places, sheet, pick: picked0, sealFirst, appAsking, transfers }: { at: Location; /** The app whose "more space" is asked about (`app=<account>` of the address). */ appAsking: string | null; places: Location[]; sheet: string | null; pick: string | null; /** Whether "Seal" starts ticked (it does, unless the address says `seal=0`). */ sealFirst: boolean; transfers: Transfer[] }) => {
    const client = useQueryClient();
    const files = useQuery({ queryKey: ["files", at.id], queryFn: () => data.files(at.id), enabled: at.kind !== "ipfs" && at.state !== "not-verified" && at.state !== "needs-approval" });
    const [picked, setPicked] = useState<Set<string>>(new Set(picked0 ? [picked0] : []));
    const [seal, setSeal] = useState(sealFirst);
    const trust = useTrust();
    const [said, setSaid] = useState("");
    const input = useRef<HTMLInputElement>(null);
    const again = () => client.invalidateQueries({ queryKey: ["locations"] });
    const check = useMutation({ mutationFn: () => data.checkAgain(at.id), onSuccess: (now) => (setSaid(now.state === "ok" ? "" : `Asked again: ${about(now)}.`), again()) });
    const here = place(at.id);
    const shut = () => go(here);
    const can = usable(at);
    const names = [...picked];
    const bytes = (files.data ?? []).filter((f) => picked.has(f.name)).reduce((sum, f) => sum + f.size, 0);
    // Anything that writes: a place with no room opens the sheet that asks for more; an outside host is asked about first.
    const attempt = async (to: Location, run: () => Promise<unknown>) => {
        setSaid("");
        try {
            if (to.state === "needs-approval" && !(await data.askHomeToAllow(to.id))) return setSaid(`Nothing was sent: ${to.domain} was not allowed.`);
            await run();
            setPicked(new Set());
            void again();
        } catch (error) {
            if (error instanceof NoRoom) return go(`${place(error.location)}?sheet=space`);
            setSaid(why(error));
        }
    };
    const upload = (list: FileList | null) => {
        if (!list?.length) return;
        const chosen = [...list].map((file) => ({ name: file.name, size: file.size, file }));
        void attempt(at, () => data.upload(at.id, chosen, { sealed: seal }));
    };
    const send = (how: "copy" | "move", to: Location, sealed: boolean) => {
        shut();
        void attempt(to, () => data.send(how, at.id, names, to.id, { sealed }));
    };
    const remove = useMutation({
        mutationFn: () => data.remove(at.id, names),
        onSuccess: () => (setPicked(new Set()), client.invalidateQueries({ queryKey: ["files"] })),
        onError: (error) => setSaid(why(error)),
    });
    const usage =
        at.kind === "network"
            ? `${size(at.usedBytes)} kept · ${at.price}`
            : `${size(at.usedBytes)}${at.quotaBytes ? ` of ${size(at.quotaBytes)}` : ""} kept${at.price ? ` · ${at.price}` : ""}`;
    const tight = at.kind === "host" && at.state === "ok" && room(at) < 100 * 2 ** 20;
    const open = files.data?.find((f) => f.name === picked0);
    return (
        <section className="flex min-h-0 min-w-0 flex-1 flex-col">
            <header className="border-b px-5 pt-4 pb-3 narrow:px-4 narrow:pt-2">
                <Button variant="ghost" size="lg" className={cn("-ml-2 hidden narrow:inline-flex", tall)} onClick={() => go("/")}>
                    <ArrowLeft /> Places
                </Button>
                <h1 className="flex flex-wrap items-center gap-2 text-xl font-semibold">
                    <PlaceIcon kind={at.kind} className="size-5" /> {at.title}
                    {at.kind === "host" && at.title !== at.domain && <span className="text-muted-foreground text-sm font-normal">{at.domain}</span>}
                    {at.kind === "host" && at.state !== "not-verified" && <span className="rounded-full border border-emerald-600/50 px-2 py-0.5 text-xs font-medium text-emerald-700 dark:text-emerald-400">✓ verified</span>}
                    {at.state !== "ok" && <span className={cn("rounded-full border border-amber-600/60 px-2 py-0.5 text-xs font-medium", warn)}>{{ unreachable: "not answering", "not-verified": "not verified", "needs-approval": "not allowed yet", "no-keys": "needs vault keys", ok: "" }[at.state]}</span>}
                    {at.ms !== null && <span className="text-muted-foreground rounded-full border px-2 py-0.5 text-xs font-medium">{at.ms} ms</span>}
                </h1>
                {at.kind !== "ipfs" && <p className="text-muted-foreground mt-1 text-sm">{usage}</p>}
                {at.quotaBytes > 0 && at.kind !== "ipfs" && (
                    <div className="bg-muted mt-2 h-1.5 max-w-md overflow-hidden rounded-full" role="meter" aria-label="Room used" aria-valuemin={0} aria-valuemax={at.quotaBytes} aria-valuenow={at.usedBytes}>
                        <div className={cn("h-full rounded-full", tight ? "bg-amber-500" : "bg-primary")} style={{ width: `${Math.min(100, (100 * at.usedBytes) / at.quotaBytes)}%` }} />
                    </div>
                )}
            </header>
            {at.kind === "ipfs" ? (
                <div className="min-h-0 flex-1 overflow-auto">
                    <ById places={places} asked={new URLSearchParams(window.location.hash.split("?")[1] ?? "").get("cid") ?? ""} />
                </div>
            ) : (
                <>
                    {at.kind === "device" && <DeviceNote network={places.find((l) => l.kind === "network")?.title ?? "the network"} />}
                    {at.kind === "network" && <Note>{networkWords(at, trust)}</Note>}
                    {at.state === "unreachable" && (
                        <Note tone="warn">
                            <span className="min-w-0 flex-1 basis-64">
                                {at.title} is not answering (it last answered {ago(at.seen)}). Nothing there can be opened, added or deleted until it answers. Below is what this device remembers of it.
                            </span>
                            <Button variant="outline" size="lg" className={tall} disabled={check.isPending} onClick={() => check.mutate()}>
                                {check.isPending ? "Asking…" : "Check again"}
                            </Button>
                        </Note>
                    )}
                    {at.state === "not-verified" && (
                        <Note tone="warn">
                            <span className="min-w-0 flex-1 basis-64">
                                The node at {at.domain} did not prove it is the host that registered this domain. Nothing is sent to it, and nothing can be kept there until it does.
                            </span>
                            <Button variant="outline" size="lg" className={tall} disabled={check.isPending} onClick={() => check.mutate()}>
                                {check.isPending ? "Asking…" : "Check again"}
                            </Button>
                            {at.thisDeviceOnly && (
                                <Button variant="ghost" size="lg" className={tall} onClick={() => data.forget(at.id).then(() => (again(), go("/")))}>
                                    Remove
                                </Button>
                            )}
                        </Note>
                    )}
                    {at.state === "needs-approval" && (
                        <Note>
                            <span className="text-foreground min-w-0 flex-1 basis-64">
                                {at.domain} is outside Psinet. Files may contact it only after you allow it, and it is Psinet that asks you, not Files. If you allow it, {at.title} learns which network you came from and your internet
                                address.
                            </span>
                            <Button size="lg" className={tall} onClick={() => data.askHomeToAllow(at.id).then((yes) => (setSaid(yes ? "" : `${at.domain} was not allowed. Nothing was sent to it.`), again()))}>
                                Ask to allow it
                            </Button>
                        </Note>
                    )}
                    {at.state === "no-keys" && <Note>This account signs in with a key file and has no vault keys, so it cannot seal files or prove itself to a host yet. Files kept on Psinet and on this device work as before.</Note>}
                    {tight && (
                        <Note tone="warn">
                            <span className="min-w-0 flex-1 basis-64">
                                {at.title} has {size(room(at))} of room left for you.
                            </span>
                            <Button variant="outline" size="lg" className={tall} onClick={() => go(`${here}?sheet=space`)}>
                                Get more space
                            </Button>
                        </Note>
                    )}
                    <div className="flex flex-wrap items-center gap-2 px-5 py-3 narrow:px-4">
                        <input ref={input} type="file" multiple hidden onChange={(e) => (upload(e.target.files), (e.target.value = ""))} />
                        <Button size="lg" className={tall} disabled={!can} onClick={() => input.current?.click()}>
                            <Upload /> Upload
                        </Button>
                        <Button variant="outline" size="lg" className={tall} disabled={!can || !names.length} onClick={() => go(`${here}?sheet=copy`)}>
                            Copy to…
                        </Button>
                        <Button variant="outline" size="lg" className={tall} disabled={!can || !names.length} onClick={() => go(`${here}?sheet=move`)}>
                            Move to…
                        </Button>
                        <Button variant="outline" size="lg" className={tall} disabled={!can || !names.length || remove.isPending} onClick={() => remove.mutate()}>
                            Delete
                        </Button>
                        {(at.kind === "host" || at.kind === "network") && (
                            <label className="text-muted-foreground ml-auto flex min-h-9 items-center gap-2 text-sm narrow:ml-0 narrow:min-h-11 narrow:w-full">
                                <input type="checkbox" className="size-4.5 rounded" checked={seal} onChange={(e) => setSeal(e.target.checked)} /> Seal what I upload
                            </label>
                        )}
                    </div>
                    {(at.kind === "host" || at.kind === "network") && !seal && <p className="text-muted-foreground px-5 pb-2 text-sm narrow:px-4">What you upload now: {secrecy({ read: "listed", readers: 0, sealed: false }, at, trust)}</p>}
                    {said && (
                        <p role="status" className={cn("px-5 pb-2 text-sm narrow:px-4", warn)}>
                            {said}
                        </p>
                    )}
                    <div className="min-h-0 flex-1 overflow-auto px-2 narrow:px-0">
                        {at.state === "not-verified" || at.state === "needs-approval" ? (
                            <p className="text-muted-foreground px-5 py-14 text-center">{at.state === "not-verified" ? "Nothing can be kept here until the host is verified." : "Nothing is shown until you allow it."}</p>
                        ) : files.isPending ? (
                            <div aria-busy className="grid gap-2 p-3">
                                {[0, 1, 2, 3].map((i) => (
                                    <Skeleton key={i} className="h-10 rounded-lg" />
                                ))}
                            </div>
                        ) : files.isError ? (
                            <Failed error={files.error} again={() => files.refetch()} />
                        ) : files.data.length === 0 ? (
                            <p className="text-muted-foreground px-5 py-14 text-center">{can ? "Nothing here yet. Upload a file, or copy one from another place." : "Nothing is kept here."}</p>
                        ) : (
                            files.data.map((file) => (
                                <Row
                                    key={file.name}
                                    file={file}
                                    at={at}
                                    places={places}
                                    dim={at.state === "unreachable"}
                                    picked={picked.has(file.name)}
                                    pick={() => setPicked((old) => (old.has(file.name) ? new Set([...old].filter((n) => n !== file.name)) : new Set([...old, file.name])))}
                                    open={() => (setPicked(new Set([file.name])), go(`${here}?sheet=file&pick=${encodeURIComponent(file.name)}`))}
                                />
                            ))
                        )}
                    </div>
                </>
            )}
            <Transfers transfers={transfers} places={places} />
            {(sheet === "copy" || sheet === "move") && names.length > 0 && <SendSheet sealFirst={sealFirst} how={sheet} from={at} names={names} bytes={bytes} places={places} send={(to, sealed) => send(sheet, to, sealed)} shut={shut} />}
            {sheet === "file" && open && (
                <FileSheet file={open} at={at} places={places} shut={shut} act={(what) => (what === "delete" ? (shut(), remove.mutate()) : go(`${here}?sheet=${what}`))} />
            )}
            {sheet === "space" && <SpaceSheet at={at} shut={shut} />}
            {sheet === "app-space" && appAsking && <AppSpaceSheet app={appAsking} network={places.find((l) => l.kind === "network")?.title ?? "the network"} shut={shut} />}
        </section>
    );
};

export const Locations = () => {
    const route = useRoute();
    const locations = useLocations();
    const transfers = useTransfers();
    const asked = route.parts[0] === "at" && route.parts[1] ? decodeURIComponent(route.parts[1]) : null;
    if (locations.isPending)
        return (
            <div aria-busy className="bg-background grid h-full grid-cols-[280px_1fr] gap-4 p-4 narrow:grid-cols-1">
                <Skeleton className="h-64 rounded-2xl" />
                <Skeleton className="h-64 rounded-2xl narrow:hidden" />
            </div>
        );
    if (locations.isError)
        return (
            <div className="bg-background text-foreground h-full p-4">
                <Failed error={locations.error} again={() => locations.refetch()} />
            </div>
        );
    const places = locations.data;
    // A desk shows a place beside the list even before one is chosen: the first host, or this device.
    const at = places.find((l) => l.id === asked) ?? places.find((l) => l.kind === "host" && l.first) ?? places[0];
    return (
        <div className="bg-background text-foreground flex h-full">
            <nav aria-label="Places" className={cn("w-[280px] flex-none overflow-auto border-r p-2 narrow:w-full narrow:border-r-0 narrow:p-3", asked && "narrow:hidden")}>
                <Places places={places} at={at.id} opened={!!asked} />
            </nav>
            <div className={cn("flex min-w-0 flex-1", !asked && "narrow:hidden")}>
                <Pane key={at.id} at={at} places={places} sheet={route.asked.get("sheet")} pick={route.asked.get("pick")} sealFirst={route.asked.get("seal") !== "0"} appAsking={route.asked.get("app")} transfers={transfers} />
            </div>
        </div>
    );
};
