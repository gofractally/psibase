// The small pieces every view of the page is drawn with.
import { BadgeCheck, CircleAlert, Star } from "lucide-react";
import type { ReactNode } from "react";

import type { Host, Ping } from "@/data";
import { ago, speedWord, why } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const HUES = [232, 152, 174, 4, 280, 40];
const hue = (name: string) => HUES[[...name].reduce((sum, c) => sum + c.charCodeAt(0), 0) % HUES.length];

/** A host's picture: its account's profile picture, or the first letter of its name. */
export const Picture = ({ host, big }: { host: Host; big?: boolean }) => {
    const size = big ? "size-16 rounded-2xl text-2xl" : "size-11 rounded-xl text-lg";
    return host.picture ? (
        <img src={host.picture} alt="" className={cn("flex-none object-cover", size)} />
    ) : (
        <span aria-hidden className={cn("grid flex-none place-items-center font-bold text-white", size)} style={{ background: `hsl(${hue(host.account)} 55% 42%)` }}>
            {(host.name || host.account)[0].toUpperCase()}
        </span>
    );
};

export const Chip = ({ children, tone, title }: { children: ReactNode; tone?: "good" | "warn" | "plain"; title?: string }) => (
    <span
        title={title}
        className={cn(
            "inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-xs font-medium whitespace-nowrap",
            tone === "good" && "border-emerald-600/50 text-emerald-700 dark:text-emerald-400",
            tone === "warn" && "border-amber-600/60 text-amber-700 dark:text-amber-400",
            (!tone || tone === "plain") && "text-muted-foreground",
        )}
    >
        {children}
    </span>
);

export const Verified = ({ host }: { host: Host }) =>
    host.verified ? (
        <Chip tone="good" title={`The chain says @${host.account} claims ${host.domain}, and the node at ${host.domain} signed a fresh challenge with the key @${host.account} published.`}>
            <BadgeCheck className="size-3.5" /> verified
        </Chip>
    ) : (
        <Chip tone="warn" title={`The node at ${host.domain} did not prove it is @${host.account}.`}>
            <CircleAlert className="size-3.5" /> not verified
        </Chip>
    );

export const Stars = ({ host }: { host: Host }) =>
    host.reviews ? (
        <span className="whitespace-nowrap">
            <Star className="mb-0.5 inline size-3.5 fill-amber-500 text-amber-500" /> {host.stars.toFixed(1)} <span className="text-muted-foreground">({host.reviews})</span>
        </span>
    ) : (
        <span className="text-muted-foreground">no reviews yet</span>
    );

/** What a measurement from this device said. */
export const Speed = ({ ping, busy }: { ping?: Ping; busy?: boolean }) => {
    if (busy) return <span className="text-muted-foreground">measuring…</span>;
    if (!ping) return <span className="text-muted-foreground">speed not measured</span>;
    if (ping.ms === null) return <span className="text-amber-700 dark:text-amber-400">did not answer · {ago(ping.at)}</span>;
    return (
        <span className="whitespace-nowrap">
            <b className="font-semibold">{ping.ms} ms</b> {speedWord(ping.ms)} <span className="text-muted-foreground">· {ago(ping.at)}</span>
        </span>
    );
};

/** An answer that did not come: what was said, and a way to ask again. */
export const Failed = ({ error, again }: { error: unknown; again: () => void }) => (
    <div role="alert" className="border-destructive/50 mx-auto mt-10 max-w-md rounded-2xl border p-5 text-center">
        <CircleAlert className="text-destructive mx-auto mb-2 size-6" />
        <p className="mb-3">{why(error)}</p>
        <Button variant="outline" onClick={again}>
            Try again
        </Button>
    </div>
);

export const Waiting = ({ rows = 3 }: { rows?: number }) => (
    <div aria-busy className="grid gap-3">
        {Array.from({ length: rows }, (_, i) => (
            <Skeleton key={i} className="h-28 rounded-2xl" />
        ))}
    </div>
);

export const Box = ({ title, children, className }: { title?: string; children: ReactNode; className?: string }) => (
    <section className={cn("bg-card rounded-2xl border p-4", className)}>
        {title && <h3 className="mb-2 text-[0.95em] font-semibold">{title}</h3>}
        {children}
    </section>
);

/** A short line saying what happened, under whatever was pressed. */
export const Said = ({ words, bad }: { words: string; bad?: boolean }) =>
    words ? (
        <p role="status" className={cn("mt-2 text-sm", bad ? "text-destructive" : "text-muted-foreground")}>
            {words}
        </p>
    ) : null;
