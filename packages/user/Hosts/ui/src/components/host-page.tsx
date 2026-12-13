// A HOST'S OWN PAGE: who it is, what it costs, where it is, whether it relays, how many chose it, how quick it is
// from this device (on a press), its reviews; and "Add to my hosts".
import { ArrowLeft, Check, Gauge, Star } from "lucide-react";
import { useState } from "react";

import { Box, Chip, Failed, Picture, Said, Speed, Verified, Waiting } from "@/components/bits";

import { type Host, MAX_HOSTS, data } from "@/data";
import { go } from "@/lib/route";
import { useHost, useMeasure, useMyHosts, usePings, useReviews, useSetMyHosts, useThisDeviceOnly } from "@/lib/use-hosts";
import { count, country, why } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@shared/shadcn/ui/dialog";

const tall = "narrow:h-11 narrow:px-4";

const Fact = ({ name, children }: { name: string; children: React.ReactNode }) => (
    <>
        <dt className="text-muted-foreground narrow:mt-2">{name}</dt>
        <dd>{children}</dd>
    </>
);

/** "Add to my hosts": the public list (counted for the host), or this device only. */
const AddSheet = ({ host, open, shut }: { host: Host; open: boolean; shut: () => void }) => {
    const mine = useMyHosts();
    const set = useSetMyHosts();
    const device = useThisDeviceOnly();
    const [said, setSaid] = useState("");
    const full = (mine.data?.list.length ?? 0) >= MAX_HOSTS;
    // An outside host: Home asks the person before any app of theirs contacts it. Adding it does not wait on that.
    const then = async () => {
        if (!host.inNetwork && !(await data.allowed(host.domain))) await data.askHomeToAllow(host.domain);
        go("/mine");
    };
    const add = () => set.mutate([...(mine.data?.list ?? []), host.account], { onSuccess: then, onError: (error) => setSaid(why(error)) });
    const keep = () => device.mutate({ account: host.account, kept: true }, { onSuccess: then, onError: (error) => setSaid(why(error)) });
    return (
        <Dialog open={open} onOpenChange={(now) => !now && shut()}>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>Add {host.name} to my hosts</DialogTitle>
                    <DialogDescription>
                        Your list of hosts is public: anyone can see it, and it counts for {host.name}. Apps use it to find you: Files for where your files are, Chat for who connects you. Or keep {host.name} on this device
                        only, where nobody is told.
                    </DialogDescription>
                </DialogHeader>
                {full && (
                    <p className="text-sm text-amber-700 dark:text-amber-400">
                        Your list already holds {MAX_HOSTS} hosts, the most it can. Remove one in My hosts first, or keep {host.name} on this device only.
                    </p>
                )}
                {!host.inNetwork && <p className="text-muted-foreground text-sm">{host.domain} is outside Psinet. Psinet will ask you before an app contacts it.</p>}
                <Said words={said} bad />
                <DialogFooter>
                    <Button variant="ghost" size="lg" className={tall} onClick={shut}>
                        Cancel
                    </Button>
                    <Button variant="outline" size="lg" className={tall} disabled={device.isPending} onClick={keep}>
                        This device only
                    </Button>
                    <Button size="lg" className={tall} disabled={full || set.isPending || mine.isPending} onClick={add}>
                        {set.isPending ? "Adding…" : "Add to my hosts"}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
};

const ReviewSheet = ({ host, open, shut }: { host: Host; open: boolean; shut: () => void }) => {
    const [stars, setStars] = useState(4);
    const [text, setText] = useState("");
    const [state, setState] = useState<"" | "sending" | string>("");
    const post = async () => {
        setState("sending");
        try {
            await data.postReview(host.account, stars, text);
            shut();
            setState("");
        } catch (error) {
            setState(why(error));
        }
    };
    return (
        <Dialog open={open} onOpenChange={(now) => !now && shut()}>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>Your review of {host.name}</DialogTitle>
                    <DialogDescription>One review for each host; sending again replaces it. Only you can remove it.</DialogDescription>
                </DialogHeader>
                <div role="radiogroup" aria-label="Stars" className="flex gap-1">
                    {[1, 2, 3, 4, 5].map((n) => (
                        <button key={n} role="radio" aria-checked={stars === n} aria-label={`${n} stars`} onClick={() => setStars(n)} className="grid size-11 place-items-center">
                            <Star className={cn("size-7", n <= stars ? "fill-amber-500 text-amber-500" : "text-muted-foreground")} />
                        </button>
                    ))}
                </div>
                <textarea
                    className="bg-background min-h-24 w-full rounded-lg border p-2"
                    maxLength={1000}
                    placeholder="What should others know? (optional, up to 1,000 characters)"
                    value={text}
                    onChange={(e) => setText(e.target.value)}
                />
                <Said words={state === "sending" ? "" : state} bad />
                <DialogFooter>
                    <Button variant="ghost" size="lg" className={tall} onClick={shut}>
                        Cancel
                    </Button>
                    <Button size="lg" className={tall} disabled={state === "sending"} onClick={post}>
                        {state === "sending" ? "Posting…" : "Post"}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
};

export const HostPage = ({ account, sheet }: { account: string; sheet: string | null }) => {
    const host = useHost(account);
    const reviews = useReviews(account);
    const mine = useMyHosts();
    const pings = usePings();
    const measure = useMeasure();
    const [refused, setRefused] = useState(false);
    const back = (
        <Button variant="ghost" size="lg" className={cn("-ml-2", tall)} onClick={() => go("/")}>
            <ArrowLeft /> Hosts
        </Button>
    );
    if (host.isPending) return <div>{back}<div className="mt-3"><Waiting rows={2} /></div></div>;
    if (host.isError) return <div>{back}<Failed error={host.error} again={() => host.refetch()} /></div>;
    const h = host.data;
    if (!h) return <div>{back}<p className="text-muted-foreground py-16 text-center">No account named @{account} is a host on Psinet.</p></div>;
    const isMine = mine.data?.list.includes(h.account) || mine.data?.thisDeviceOnly.includes(h.account);
    const ping = pings.data?.find((p) => p.account === h.account);
    const shut = () => go(`/host/${h.account}`);
    // Measuring an outside host needs the person's leave, which only Home can ask for.
    const press = async () => {
        setRefused(false);
        if (!h.inNetwork && !(await data.allowed(h.domain)) && !(await data.askHomeToAllow(h.domain))) return setRefused(true);
        measure.mutate([h.account]);
    };
    return (
        <div className="max-w-[860px]">
            {back}
            <div className="mt-3 flex flex-wrap items-center gap-4">
                <Picture host={h} big />
                <div className="min-w-0 flex-1">
                    <h1 className="flex flex-wrap items-center gap-2 text-2xl font-semibold">
                        {h.name || `@${h.account}`} <Verified host={h} />
                    </h1>
                    <div className="text-muted-foreground text-sm">
                        @{h.account} · {h.domain} {h.producer && <Chip>producer</Chip>} {!h.inNetwork && <Chip>outside Psinet</Chip>}
                    </div>
                    <div>{h.pitch}</div>
                </div>
                <div className="narrow:w-full">
                    {isMine ? (
                        <Button variant="outline" size="lg" className={cn(tall, "narrow:w-full")} onClick={() => go("/mine")}>
                            <Check /> One of your hosts
                        </Button>
                    ) : (
                        <Button size="lg" className={cn(tall, "narrow:w-full")} disabled={!h.verified} onClick={() => go(`/host/${h.account}?sheet=add`)}>
                            Add to my hosts
                        </Button>
                    )}
                </div>
            </div>
            {!h.verified && (
                <Box className="mt-4 border-amber-600/60">
                    The account @{h.account} says it serves from {h.domain}, but the node at that domain did not prove it. Nothing is sent to it, and it cannot be added.
                </Box>
            )}
            <Box title="At a glance" className="mt-4">
                <dl className="grid grid-cols-[190px_1fr] gap-x-3 gap-y-1.5 narrow:grid-cols-1 narrow:gap-y-0">
                    <Fact name="Storage">
                        <b className="font-semibold">{h.storagePrice} PSI</b> per GB each month
                    </Fact>
                    <Fact name="Transfer">{h.transferPrice} PSI per GB sent or received</Fact>
                    <Fact name="Relay">
                        {h.offers.includes("relay") ? (
                            <>
                                <Chip tone="good">offered</Chip> for two devices that cannot reach each other; what it carries is counted as transfer, at the same price
                            </>
                        ) : (
                            <>
                                <Chip>not offered</Chip> <span className="text-muted-foreground">Chat and calls through this host work only when your devices reach each other directly.</span>
                            </>
                        )}
                    </Fact>
                    <Fact name="Before you pay">it lets you run up {h.grace} PSI of use; past what you paid ahead plus that, reads and its relay stop until you pay (nothing is deleted)</Fact>
                    <Fact name="Where its nodes are (as it says)">
                        <span className="flex flex-wrap gap-1.5">
                            {h.countries.map((c) => (
                                <Chip key={c}>{country(c)}</Chip>
                            ))}
                        </span>
                    </Fact>
                    <Fact name="It offers">
                        <span className="flex flex-wrap gap-1.5">
                            {h.offers.map((o) => (
                                <Chip key={o}>{o}</Chip>
                            ))}
                        </span>
                    </Fact>
                    <Fact name="Chosen by">
                        <b className="font-semibold">{count(h.firstChoiceOf)}</b> accounts as their first host, <b className="font-semibold">{count(h.listedBy)}</b> list it{" "}
                        <span className="text-muted-foreground text-sm">· accounts, not people</span>
                    </Fact>
                    <Fact name="Speed from this device">
                        <span className="flex flex-wrap items-center gap-2">
                            <Speed ping={ping} busy={measure.isPending} />
                            <Button variant="outline" size="lg" className={tall} disabled={measure.isPending || !h.verified} onClick={press}>
                                <Gauge /> Measure
                            </Button>
                        </span>
                        <Said words={refused ? `Not measured: ${h.domain} was not allowed.` : ""} />
                    </Fact>
                    <Fact name="Key its nodes sign with">
                        <span className="text-muted-foreground font-mono text-sm">{h.key}</span>
                    </Fact>
                </dl>
            </Box>
            {h.points.length > 0 && (
                <Box title={`Why ${h.name}`} className="mt-4">
                    <ul className="mb-2 list-disc pl-5">
                        {h.points.map((p) => (
                            <li key={p}>{p}</li>
                        ))}
                    </ul>
                    <div className="whitespace-pre-wrap">{h.about}</div>
                </Box>
            )}
            <Box title="Reviews" className="mt-4">
                <div className="flex flex-wrap items-center gap-6">
                    <div>
                        <div className="text-4xl font-bold">{h.reviews ? h.stars.toFixed(1) : "–"}</div>
                        <div className="text-muted-foreground text-sm">{count(h.reviews)} reviews</div>
                    </div>
                    <div className="text-muted-foreground grid w-64 grid-cols-[1.5rem_1fr_2rem] items-center gap-x-2 gap-y-1 text-xs narrow:w-full narrow:flex-1">
                        {h.starCounts.map((n, i) => (
                            <span key={i} className="contents">
                                <span>{5 - i}★</span>
                                <span className="bg-muted h-1.5 overflow-hidden rounded">
                                    <span className="block h-full bg-amber-500" style={{ width: `${h.reviews ? (100 * n) / h.reviews : 0}%` }} />
                                </span>
                                <span>{n}</span>
                            </span>
                        ))}
                    </div>
                    <Button size="lg" className={cn("ml-auto narrow:ml-0 narrow:w-full", tall)} onClick={() => go(`/host/${h.account}?sheet=review`)}>
                        Write a review
                    </Button>
                </div>
                {reviews.isError ? (
                    <Said words="The reviews did not load." bad />
                ) : reviews.data?.length ? (
                    reviews.data.map((r) => (
                        <article key={r.account} className="mt-3 border-t pt-3">
                            <b>{r.name}</b>{" "}
                            <span className="text-muted-foreground text-sm">
                                @{r.account} · {r.when}
                            </span>
                            <div aria-label={`${r.stars} of 5 stars`}>
                                {[1, 2, 3, 4, 5].map((n) => (
                                    <Star key={n} className={cn("inline size-3.5", n <= r.stars ? "fill-amber-500 text-amber-500" : "text-muted-foreground")} />
                                ))}
                            </div>
                            <p>{r.text}</p>
                        </article>
                    ))
                ) : (
                    !reviews.isPending && <p className="text-muted-foreground mt-3">Nobody has reviewed this host yet.</p>
                )}
            </Box>
            <AddSheet host={h} open={sheet === "add"} shut={shut} />
            <ReviewSheet host={h} open={sheet === "review"} shut={shut} />
        </div>
    );
};
