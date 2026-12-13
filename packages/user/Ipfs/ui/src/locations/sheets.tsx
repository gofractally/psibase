// The view's own sheets: where to copy or move to, one file's state, and asking a host for more space.
// (The sheet that asks whether Files may contact an outside host is NOT here: it is Home's, drawn by the dock.)
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Globe, Laptop, Lock, LockOpen, Server, Users } from "lucide-react";
import { useState } from "react";

import { type FileRow, type Location, type NetworkTrust, type ReadLevel, data } from "@/data";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@shared/shadcn/ui/dialog";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

import { canSeal, destination, room, secrecy, served, servedWords, size, usable, why } from "./words";

const tall = "narrow:h-11 narrow:px-4";

/** Who runs the network's nodes; until it is known, the careful reading (a closed set, number unknown). */
export const useTrust = (): NetworkTrust => useQuery({ queryKey: ["network-trust"], queryFn: () => data.networkTrust() }).data ?? { openToMirror: false };

export const PlaceIcon = ({ kind, className }: { kind: Location["kind"]; className?: string }) => {
    const Icon = kind === "device" ? Laptop : kind === "network" ? Globe : Server;
    return kind === "ipfs" ? <span className={cn("grid place-items-center font-mono font-bold", className)}>#</span> : <Icon className={className} />;
};

/** Copy to… / Move to…: the other places, each with what sending there means, and whether the copy is sealed. */
export const SendSheet = ({ sealFirst, how, from, names, bytes, places, send, shut }: { sealFirst: boolean; how: "copy" | "move"; from: Location; names: string[]; bytes: number; places: Location[]; send: (to: Location, sealed: boolean) => void; shut: () => void }) => {
    const trust = useTrust();
    const [sealed, setSealed] = useState(sealFirst);
    const copy = { read: "listed" as const, readers: 0, sealed };
    const network = places.find((l) => l.kind === "network");
    return (
    <Dialog open onOpenChange={(now) => !now && shut()}>
        <DialogContent>
            <DialogHeader>
                <DialogTitle>
                    {how === "move" ? "Move" : "Copy"} {names.length === 1 ? names[0] : `${names.length} files`} to…
                </DialogTitle>
                <DialogDescription>
                    {how === "move"
                        ? "A move is a copy, a check that the copy is the same file (by its content id), and only then a delete here."
                        : "The copy is checked against the file's content id when it arrives."}
                </DialogDescription>
            </DialogHeader>
            <div className="grid gap-2">
                {places
                    .filter((l) => l.id !== from.id && l.kind !== "ipfs")
                    .map((l) => {
                        const full = usable(l) && room(l) < bytes;
                        return (
                            <button
                                key={l.id}
                                disabled={!usable(l) && l.state !== "needs-approval"}
                                onClick={() => send(l, sealed)}
                                className="hover:bg-muted flex min-h-11 items-center gap-3 rounded-xl border p-3 text-left disabled:opacity-50 disabled:hover:bg-transparent"
                            >
                                <PlaceIcon kind={l.kind} className="size-5 flex-none" />
                                <span className="min-w-0 flex-1">
                                    <b className="block">{l.title}</b>
                                    <span className={cn("block text-sm", full ? "text-amber-700 dark:text-amber-400" : "text-muted-foreground")}>
                                        {full ? `Only ${size(room(l))} of room left: you will be asked about more space` : destination(l, sealed)}
                                    </span>
                                </span>
                                {l.ms !== null && <span className="text-muted-foreground text-sm whitespace-nowrap">{l.ms} ms</span>}
                            </button>
                        );
                    })}
            </div>
            <div className="grid gap-1 text-sm">
                <label className="flex min-h-9 items-center gap-2 font-medium narrow:min-h-11">
                    <input type="checkbox" className="size-4.5 rounded" checked={sealed} onChange={(e) => setSealed(e.target.checked)} /> Seal the copy
                </label>
                {sealed ? (
                    <p className="text-muted-foreground">Encrypted on this device before it leaves. Only you can open it: not the host, and not the people who run the network's nodes. The copy is served only to you.</p>
                ) : (
                    <>
                        {network && (
                            <p className="text-muted-foreground">
                                <b className="font-medium">On {network.title}.</b> {secrecy(copy, network, trust)}
                            </p>
                        )}
                        <p className="text-muted-foreground">
                            <b className="font-medium">At a host.</b> Not encrypted. The host could read it; its software serves it only to you. Seal it to keep it private.
                        </p>
                    </>
                )}
            </div>
            <DialogFooter>
                <Button variant="ghost" size="lg" className={tall} onClick={shut}>
                    Cancel
                </Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
    );
};

/** One file: who it is served to, who could read it anyway, and every place that keeps it. */
export const FileSheet = ({ file, at, places, shut, act }: { file: FileRow; at: Location; places: Location[]; shut: () => void; act: (what: "copy" | "move" | "delete") => void }) => {
    const client = useQueryClient();
    const trust = useTrust();
    const done = { onSuccess: () => client.invalidateQueries({ queryKey: ["files"] }) };
    const seal = useMutation({ mutationFn: () => data.seal(at.id, [file.name]), ...done });
    const read = useMutation({ mutationFn: (level: ReadLevel) => data.setRead(at.id, [file.name], level), ...done });
    const failed = seal.error ?? read.error;
    const levels: [ReadLevel, string][] = [
        ["listed", file.read === "listed" ? served(file) : "Only you"],
        ["signed-in", "Anyone signed in"],
        ["public", "Public"],
    ];
    const everywhere = [at, ...places.filter((l) => file.alsoAt.includes(l.id))];
    return (
        <Dialog open onOpenChange={(now) => !now && shut()}>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle className="break-all">{file.name}</DialogTitle>
                    <DialogDescription>
                        {file.folder ? "Folder" : size(file.size)} · at {at.title}
                    </DialogDescription>
                </DialogHeader>
                <dl className="grid gap-3">
                    {at.kind === "device" ? (
                        <div className="flex items-start gap-3">
                            <Laptop className="text-muted-foreground mt-0.5 size-5 flex-none" />
                            <div>
                                <dt className="font-medium">On this device</dt>
                                <dd className="text-muted-foreground text-sm">{secrecy(file, at, trust)}</dd>
                            </div>
                        </div>
                    ) : (
                        <>
                            <div className="flex items-start gap-3">
                                <Users className="text-muted-foreground mt-0.5 size-5 flex-none" />
                                <div className="min-w-0 flex-1">
                                    <dt className="font-medium">Served to: {served(file)}</dt>
                                    <dd className="text-muted-foreground text-sm">
                                        {servedWords(file)}
                                        <span role="group" aria-label="Who it is served to" className="mt-2 flex flex-wrap gap-2">
                                            {levels.map(([level, label]) => (
                                                <Button key={level} variant={file.read === level ? "secondary" : "outline"} size="lg" className={tall} aria-pressed={file.read === level} disabled={read.isPending || (file.sealed && level !== "listed")} onClick={() => file.read !== level && read.mutate(level)}>
                                                    {label}
                                                </Button>
                                            ))}
                                        </span>
                                        {file.sealed && <span className="mt-2 block">A sealed file is served only to readers holding its key.</span>}
                                    </dd>
                                </div>
                            </div>
                            <div className="flex items-start gap-3">
                                {file.sealed ? <Lock className="mt-0.5 size-5 flex-none text-emerald-600" /> : <LockOpen className="text-muted-foreground mt-0.5 size-5 flex-none" />}
                                <div className="min-w-0 flex-1">
                                    <dt className="font-medium">{file.sealed ? "Sealed" : "Not sealed"}</dt>
                                    <dd className="text-muted-foreground text-sm">
                                        {secrecy(file, at, trust)}
                                        {canSeal(file, at) && (
                                            <span className="mt-2 block">
                                                <Button variant="outline" size="lg" className={tall} disabled={seal.isPending} onClick={() => seal.mutate()}>
                                                    <Lock /> Seal
                                                </Button>
                                            </span>
                                        )}
                                    </dd>
                                </div>
                            </div>
                            {failed && (
                                <p role="alert" className="text-sm text-amber-700 dark:text-amber-400">
                                    {why(failed)}
                                </p>
                            )}
                        </>
                    )}
                    <div>
                        <dt className="mb-1 font-medium">Where it is kept</dt>
                        <dd className="grid gap-1">
                            {everywhere.map((l) => (
                                <span key={l.id} className="flex items-center gap-2 text-sm">
                                    <Check className="size-4 text-emerald-600" /> {l.title} {l.id === at.id && <span className="text-muted-foreground">(here)</span>}
                                    {l.state === "unreachable" && <span className="text-amber-700 dark:text-amber-400">not answering now</span>}
                                </span>
                            ))}
                            {everywhere.length === 1 && <span className="text-sm text-amber-700 dark:text-amber-400">Only here. If this place loses it, it is gone: keep a copy in a second place.</span>}
                        </dd>
                    </div>
                    <div>
                        <dt className="font-medium">Content id</dt>
                        <dd className="text-muted-foreground font-mono text-sm break-all">{file.cid}</dd>
                    </div>
                </dl>
                <DialogFooter>
                    <Button variant="destructive" size="lg" className={tall} onClick={() => act("delete")}>
                        Delete here
                    </Button>
                    <Button variant="outline" size="lg" className={tall} onClick={() => act("move")}>
                        Move to…
                    </Button>
                    <Button size="lg" className={tall} onClick={() => act("copy")}>
                        Copy to…
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
};

/** Which of the two kinds of "more space" a sheet is, said over its title so that they are never taken for each other. */
const Kind = ({ children }: { children: string }) => <p className="text-muted-foreground text-xs font-medium tracking-wide uppercase">{children}</p>;

/**
 * AN APP ASKS YOU FOR MORE OF YOUR SPACE: the app keeps its files in the person's own Files, inside the room the
 * person gave it, and it is short. It said how much more it needs and sent the person here: only Files changes
 * that room. (Not to be taken for `SpaceSheet`, where the person asks a host.)
 */
export const AppSpaceSheet = ({ app, network, shut }: { app: string; network: string; shut: () => void }) => {
    const client = useQueryClient();
    const asked = useQuery({ queryKey: ["app-space", app], queryFn: () => data.appSpace(app) });
    const [chosen, setChosen] = useState<number | null>(null);
    const give = useMutation({ mutationFn: (quota: number) => data.giveAppSpace(app, quota), onSuccess: () => client.invalidateQueries({ queryKey: ["app-space", app] }) });
    const a = asked.data;
    const MB = 2 ** 20;
    // (What is needed, rounded up to whole MB, then twice and four times that.)
    const least = a ? Math.ceil((a.quotaBytes + a.needBytes) / MB) * MB : 0;
    const choices = [least, least * 2, least * 4];
    const pick = chosen ?? least;
    return (
        <Dialog open onOpenChange={(now) => !now && shut()}>
            <DialogContent>
                <DialogHeader>
                    <Kind>An app asks you · your own space</Kind>
                    <DialogTitle>{a ? (give.isSuccess ? `${a.name} now has ${size(a.quotaBytes)}` : `${a.name} asks for more of your space`) : "An app asks for more of your space"}</DialogTitle>
                    {a && (
                        <DialogDescription>
                            {give.isSuccess
                                ? `Go back to ${a.name} and add ${a.what} again.`
                                : `${a.name} keeps its files in your own Files on ${network}, inside the room you gave it: it uses ${size(a.usedBytes)} of ${size(a.quotaBytes)}. It needs ${size(a.needBytes)} more to keep ${a.what}.`}
                        </DialogDescription>
                    )}
                </DialogHeader>
                {asked.isPending ? (
                    <Skeleton className="h-36 rounded-xl" />
                ) : asked.isError ? (
                    <p role="alert" className="text-destructive text-sm">
                        {why(asked.error)}{" "}
                        <button className="underline" onClick={() => asked.refetch()}>
                            Try again
                        </button>
                    </p>
                ) : give.isSuccess ? null : (
                    <>
                        <div role="radiogroup" aria-label={`Room for ${asked.data.name}`} className="grid gap-2">
                            {choices.map((quota, i) => (
                                <button key={quota} role="radio" aria-checked={pick === quota} onClick={() => setChosen(quota)} className={cn("hover:bg-muted flex min-h-11 items-center justify-between gap-3 rounded-xl border p-3 text-left", pick === quota && "border-primary bg-muted")}>
                                    <b>{size(quota)}</b>
                                    <span className="text-muted-foreground text-sm">{i === 0 ? "what it needs now" : "room to spare"}</span>
                                </button>
                            ))}
                        </div>
                        <p className="text-muted-foreground text-sm">
                            This is a limit on what {asked.data.name} may keep for you, not a payment. You pay for what is kept, as it is kept: {asked.data.pricePerMb} PSI to keep 1 MB on {network} now. No host is asked: this is your own room.
                        </p>
                    </>
                )}
                {give.isError && <p className="text-destructive text-sm">{why(give.error)}</p>}
                <DialogFooter>
                    <Button variant="ghost" size="lg" className={tall} onClick={shut}>
                        {give.isSuccess ? "Done" : "Not now"}
                    </Button>
                    {a && !give.isSuccess && (
                        <Button size="lg" className={tall} disabled={give.isPending} onClick={() => give.mutate(pick)}>
                            Give {a.name} {size(pick)}
                        </Button>
                    )}
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
};

/** YOU ASK A HOST FOR MORE ROOM: a host has no room left for the person; what more costs there, and asking for it. */
export const SpaceSheet = ({ at, shut }: { at: Location; shut: () => void }) => {
    const client = useQueryClient();
    const offer = useQuery({ queryKey: ["more-space", at.id], queryFn: () => data.moreSpace(at.id) });
    const [chosen, setChosen] = useState<number | null>(null);
    const ask = useMutation({ mutationFn: (quota: number) => data.askForSpace(at.id, quota), onSuccess: () => (client.invalidateQueries({ queryKey: ["locations"] }), shut()) });
    return (
        <Dialog open onOpenChange={(now) => !now && shut()}>
            <DialogContent>
                <DialogHeader>
                    <Kind>You ask a host · the host's space</Kind>
                    <DialogTitle>{at.title} has no room left for you</DialogTitle>
                    <DialogDescription>
                        You keep {size(at.usedBytes)} of the {size(at.quotaBytes)} you have there. Ask {at.title} for more, or make room: delete files there, or move some to another place.
                    </DialogDescription>
                </DialogHeader>
                {offer.isPending ? (
                    <Skeleton className="h-36 rounded-xl" />
                ) : offer.isError ? (
                    <p role="alert" className="text-destructive text-sm">
                        {why(offer.error)}{" "}
                        <button className="underline" onClick={() => offer.refetch()}>
                            Try again
                        </button>
                    </p>
                ) : (
                    <>
                        <div role="radiogroup" aria-label="Room" className="grid gap-2">
                            {offer.data.choices.map((choice) => (
                                <button
                                    key={choice.quotaBytes}
                                    role="radio"
                                    aria-checked={chosen === choice.quotaBytes}
                                    onClick={() => setChosen(choice.quotaBytes)}
                                    className={cn("hover:bg-muted flex min-h-11 items-center justify-between gap-3 rounded-xl border p-3 text-left", chosen === choice.quotaBytes && "border-primary bg-muted")}
                                >
                                    <b>{size(choice.quotaBytes)}</b>
                                    <span className="text-muted-foreground text-sm">up to {choice.monthly} PSI each month when full</span>
                                </button>
                            ))}
                        </div>
                        <p className="text-muted-foreground text-sm">
                            You pay for what you keep, not for the room: {at.price}. It is taken from what you paid ahead to {at.title} ({offer.data.prepaid} PSI now). Balances and statements are in Resources.
                        </p>
                    </>
                )}
                {ask.isError && <p className="text-destructive text-sm">{why(ask.error)}</p>}
                <DialogFooter>
                    <Button variant="ghost" size="lg" className={tall} onClick={shut}>
                        Not now
                    </Button>
                    <Button size="lg" className={tall} disabled={chosen === null || ask.isPending} onClick={() => chosen !== null && ask.mutate(chosen)}>
                        {ask.isPending ? "Asking…" : "Ask for this much"}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
};
