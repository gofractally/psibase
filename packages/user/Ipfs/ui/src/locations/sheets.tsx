// The view's own sheets: where to copy or move to, one file's state, and asking a host for more space.
// (The sheet that asks whether Files may contact an outside host is NOT here: it is Home's, drawn by the dock.)
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Globe, Laptop, Lock, LockOpen, Server } from "lucide-react";
import { useState } from "react";

import { type FileRow, type Location, data } from "@/data";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@shared/shadcn/ui/dialog";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

import { destination, room, size, usable, why } from "./words";

const tall = "narrow:h-11 narrow:px-4";

export const PlaceIcon = ({ kind, className }: { kind: Location["kind"]; className?: string }) => {
    const Icon = kind === "device" ? Laptop : kind === "network" ? Globe : Server;
    return kind === "ipfs" ? <span className={cn("grid place-items-center font-mono font-bold", className)}>#</span> : <Icon className={className} />;
};

/** Copy to… / Move to…: the other places, each with what sending there means. */
export const SendSheet = ({ how, from, names, bytes, places, send, shut }: { how: "copy" | "move"; from: Location; names: string[]; bytes: number; places: Location[]; send: (to: Location) => void; shut: () => void }) => (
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
                                onClick={() => send(l)}
                                className="hover:bg-muted flex min-h-11 items-center gap-3 rounded-xl border p-3 text-left disabled:opacity-50 disabled:hover:bg-transparent"
                            >
                                <PlaceIcon kind={l.kind} className="size-5 flex-none" />
                                <span className="min-w-0 flex-1">
                                    <b className="block">{l.title}</b>
                                    <span className={cn("block text-sm", full ? "text-amber-700 dark:text-amber-400" : "text-muted-foreground")}>
                                        {full ? `Only ${size(room(l))} of room left: you will be asked about more space` : destination(l)}
                                    </span>
                                </span>
                                {l.ms !== null && <span className="text-muted-foreground text-sm whitespace-nowrap">{l.ms} ms</span>}
                            </button>
                        );
                    })}
            </div>
            <DialogFooter>
                <Button variant="ghost" size="lg" className={tall} onClick={shut}>
                    Cancel
                </Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
);

/** One file: whether it is sealed, whether anybody can read it, and every place that keeps it. */
export const FileSheet = ({ file, at, places, shut, act }: { file: FileRow; at: Location; places: Location[]; shut: () => void; act: (what: "copy" | "move" | "delete") => void }) => {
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
                    <div className="flex items-start gap-3">
                        {file.sealed ? <Lock className="mt-0.5 size-5 flex-none text-emerald-600" /> : <LockOpen className="text-muted-foreground mt-0.5 size-5 flex-none" />}
                        <div>
                            <dt className="font-medium">{file.sealed ? "Sealed" : "Not sealed"}</dt>
                            <dd className="text-muted-foreground text-sm">
                                {file.sealed
                                    ? `Sealed on your device before it left. ${at.title} keeps bytes it cannot read; only your keys open it.`
                                    : at.kind === "device"
                                      ? "It is on your own device, as it is."
                                      : `${at.title} can read this file.`}
                            </dd>
                        </div>
                    </div>
                    <div className="flex items-start gap-3">
                        <Globe className={cn("mt-0.5 size-5 flex-none", file.isPublic ? "text-amber-600" : "text-muted-foreground")} />
                        <div>
                            <dt className="font-medium">{file.isPublic ? "Public" : "Not public"}</dt>
                            <dd className="text-muted-foreground text-sm">
                                {file.isPublic ? "Anybody who has its address can read it here." : at.kind === "device" ? "Nobody else can reach this device's files." : "Only you can ask for it here."}
                            </dd>
                        </div>
                    </div>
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

/** A host has no room left: what more costs, and asking for it. */
export const SpaceSheet = ({ at, shut }: { at: Location; shut: () => void }) => {
    const client = useQueryClient();
    const offer = useQuery({ queryKey: ["more-space", at.id], queryFn: () => data.moreSpace(at.id) });
    const [chosen, setChosen] = useState<number | null>(null);
    const ask = useMutation({ mutationFn: (quota: number) => data.askForSpace(at.id, quota), onSuccess: () => (client.invalidateQueries({ queryKey: ["locations"] }), shut()) });
    return (
        <Dialog open onOpenChange={(now) => !now && shut()}>
            <DialogContent>
                <DialogHeader>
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
