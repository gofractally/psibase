// MY HOSTS: the public list, in the order the person prefers them (drag a row, or use the arrows), and the hosts
// kept on this device only. The first of the list is "your first host". Changing the list is one transaction.
import { ArrowDown, ArrowUp, GripVertical, X } from "lucide-react";
import { useState } from "react";

import { Box, Chip, Failed, Said, Speed, Verified, Waiting } from "@/components/bits";

import { type Host, MAX_HOSTS, type Sort } from "@/data";
import { go } from "@/lib/route";
import { useHosts, useMyHosts, usePings, useSetMyHosts, useThisDeviceOnly } from "@/lib/use-hosts";
import { why } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";

const ALL: Sort = "first-choice";
const icon = "size-9 narrow:size-11";

const About = ({ host }: { host: Host }) => {
    const pings = usePings();
    return (
        <span className="text-muted-foreground flex flex-wrap gap-x-3 text-sm">
            <span>{host.domain}</span>
            <span>{host.storagePrice} PSI per GB each month</span>
            <span>{host.offers.includes("relay") ? "relays" : "no relay"}</span>
            <Speed ping={pings.data?.find((p) => p.account === host.account)} />
        </span>
    );
};

export const Mine = () => {
    const mine = useMyHosts();
    const hosts = useHosts(ALL, "");
    const set = useSetMyHosts();
    const device = useThisDeviceOnly();
    // While a change is on its way the list is drawn as it will be.
    const [shown, setShown] = useState<string[] | null>(null);
    const [dragged, setDragged] = useState<number | null>(null);
    const [over, setOver] = useState<number | null>(null);
    const [said, setSaid] = useState("");
    if (mine.isPending || hosts.isPending) return <Waiting />;
    if (mine.isError) return <Failed error={mine.error} again={() => mine.refetch()} />;
    if (hosts.isError) return <Failed error={hosts.error} again={() => hosts.refetch()} />;
    const of = (account: string) => hosts.data.find((h) => h.account === account);
    const list = shown ?? mine.data.list;
    const change = (next: string[]) => {
        setShown(next);
        setSaid("");
        set.mutate(next, { onError: (error) => setSaid(why(error)), onSettled: () => setShown(null) });
    };
    const move = (from: number, to: number) => {
        if (to < 0 || to >= list.length || from === to) return;
        const next = [...list];
        next.splice(to, 0, ...next.splice(from, 1));
        change(next);
    };
    const empty = list.length === 0 && mine.data.thisDeviceOnly.length === 0;
    return (
        <div className="max-w-[860px]">
            <h1 className="text-2xl font-semibold">My hosts</h1>
            <p className="text-muted-foreground mt-1 mb-4 max-w-[68ch]">
                Your public list, in the order you prefer them. Anyone can see it, and each host is counted once for every account that lists it. Apps use it to find you: Files for where your files are, Chat for who
                connects you. At most {MAX_HOSTS}.
            </p>
            {empty ? (
                <Box className="py-10 text-center">
                    <p className="mb-3">You have not chosen a host yet. Without one, your files are kept on this device and on Psinet itself.</p>
                    <Button size="lg" className="narrow:h-11" onClick={() => go("/")}>
                        Find a host
                    </Button>
                </Box>
            ) : (
                <>
                    <Box title="Public · the same on all your devices">
                        {list.length === 0 && <p className="text-muted-foreground">Nothing in your public list.</p>}
                        <ol>
                            {list.map((account, i) => {
                                const host = of(account);
                                return (
                                    <li
                                        key={account}
                                        draggable
                                        onDragStart={(e) => {
                                            setDragged(i);
                                            e.dataTransfer.effectAllowed = "move";
                                        }}
                                        onDragOver={(e) => {
                                            e.preventDefault();
                                            setOver(i);
                                        }}
                                        onDragEnd={() => {
                                            setDragged(null);
                                            setOver(null);
                                        }}
                                        onDrop={(e) => {
                                            e.preventDefault();
                                            if (dragged !== null) move(dragged, i);
                                            setDragged(null);
                                            setOver(null);
                                        }}
                                        className={cn(
                                            "flex items-center gap-2 border-t py-2.5 first:border-t-0",
                                            dragged === i && "opacity-40",
                                            over === i && dragged !== null && dragged !== i && "shadow-[inset_0_2px_0_var(--ring)]",
                                        )}
                                    >
                                        <GripVertical aria-hidden className="text-muted-foreground size-5 flex-none cursor-grab narrow:hidden" />
                                        <span className="text-muted-foreground w-5 flex-none text-center">{i + 1}</span>
                                        <button className="min-w-0 flex-1 text-left" onClick={() => go(`/host/${account}`)}>
                                            <span className="flex flex-wrap items-center gap-2">
                                                <b>{host?.name || `@${account}`}</b>
                                                {host && <Verified host={host} />}
                                                {i === 0 && <Chip tone="good">your first host</Chip>}
                                                {host && !host.inNetwork && <Chip>outside Psinet</Chip>}
                                            </span>
                                            {host && <About host={host} />}
                                        </button>
                                        <Button variant="ghost" size="icon-lg" className={icon} aria-label={`Move ${host?.name ?? account} up`} disabled={i === 0 || set.isPending} onClick={() => move(i, i - 1)}>
                                            <ArrowUp />
                                        </Button>
                                        <Button
                                            variant="ghost"
                                            size="icon-lg"
                                            className={icon}
                                            aria-label={`Move ${host?.name ?? account} down`}
                                            disabled={i === list.length - 1 || set.isPending}
                                            onClick={() => move(i, i + 1)}
                                        >
                                            <ArrowDown />
                                        </Button>
                                        <Button variant="ghost" size="icon-lg" className={icon} aria-label={`Remove ${host?.name ?? account}`} disabled={set.isPending} onClick={() => change(list.filter((a) => a !== account))}>
                                            <X />
                                        </Button>
                                    </li>
                                );
                            })}
                        </ol>
                        <p className="text-muted-foreground mt-2 text-sm">
                            {set.isPending ? "Saving your list…" : `Drag a row or use the arrows to change the order. Each change is one transaction.${list.length >= MAX_HOSTS ? ` The list is full (${MAX_HOSTS}).` : ""}`}
                        </p>
                        <Said words={said} bad />
                    </Box>
                    {mine.data.thisDeviceOnly.length > 0 && (
                        <Box title="On this device only" className="mt-4">
                            <ul>
                                {mine.data.thisDeviceOnly.map((account) => {
                                    const host = of(account);
                                    return (
                                        <li key={account} className="flex flex-wrap items-center gap-2 border-t py-2.5 first:border-t-0">
                                            <button className="min-w-0 flex-1 text-left" onClick={() => go(`/host/${account}`)}>
                                                <span className="flex flex-wrap items-center gap-2">
                                                    <b>{host?.name || `@${account}`}</b>
                                                    {host && <Verified host={host} />}
                                                </span>
                                                {host && <About host={host} />}
                                            </button>
                                            <Button
                                                variant="outline"
                                                size="lg"
                                                className="narrow:h-11"
                                                disabled={list.length >= MAX_HOSTS || set.isPending || !host?.verified}
                                                onClick={() => change([...list, account])}
                                            >
                                                Make public
                                            </Button>
                                            <Button variant="ghost" size="icon-lg" className={icon} aria-label={`Remove ${host?.name ?? account}`} onClick={() => device.mutate({ account, kept: false })}>
                                                <X />
                                            </Button>
                                        </li>
                                    );
                                })}
                            </ul>
                            <p className="text-muted-foreground mt-2 text-sm">Kept in this browser. Another device will not know these, and nobody is told you use them.</p>
                        </Box>
                    )}
                    <Button size="lg" className="mt-4 narrow:h-11 narrow:w-full" onClick={() => go("/")}>
                        Find a host
                    </Button>
                </>
            )}
        </div>
    );
};
