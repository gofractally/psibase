// THE REGISTRY: every host, as the App Store lists apps. A card is the host's picture, name and one line, its
// countries, its price for a GB kept a month, its reviews, how many accounts chose it first, whether it relays,
// and how quick it is from here once the person has pressed Measure.
import { Gauge } from "lucide-react";
import { useState } from "react";

import { Chip, Failed, Picture, Speed, Stars, Verified, Waiting } from "@/components/bits";

import type { Host, Sort } from "@/data";
import { go } from "@/lib/route";
import { useHosts, useMeasure, usePings } from "@/lib/use-hosts";
import { COUNTRY, count, country as countryName } from "@/lib/words";

import { Button } from "@shared/shadcn/ui/button";

const SORTS: [Sort, string][] = [
    ["first-choice", "Most chosen first"],
    ["listed", "Most listed"],
    ["rating", "Best rated"],
    ["price", "Cheapest storage"],
    ["speed", "Quickest from here"],
];

const select = "bg-background h-9 rounded-lg border pr-8 pl-2 narrow:h-11 narrow:flex-1";

const Card = ({ host, measuring }: { host: Host; measuring: boolean }) => {
    const pings = usePings();
    const ping = pings.data?.find((p) => p.account === host.account);
    return (
        <button onClick={() => go(`/host/${host.account}`)} className="bg-card hover:border-ring flex flex-col gap-2 rounded-2xl border p-4 text-left transition-colors">
            <span className="flex w-full items-center gap-3">
                <Picture host={host} />
                <span className="min-w-0 flex-1">
                    <b className="block truncate text-[1.1em]">{host.name || `@${host.account}`}</b>
                    <span className="text-muted-foreground block truncate text-sm">{host.domain}</span>
                </span>
                <Verified host={host} />
            </span>
            <span>{host.pitch || <span className="text-muted-foreground">No listing yet.</span>}</span>
            <span className="flex flex-wrap gap-x-4 gap-y-1 text-sm">
                <Stars host={host} />
                <span>
                    <b className="font-semibold">{host.storagePrice} PSI</b> <span className="text-muted-foreground">per GB each month</span>
                </span>
                <Speed ping={ping} busy={measuring && !ping} />
            </span>
            <span className="text-muted-foreground flex flex-wrap gap-x-4 gap-y-1 text-sm">
                <span title="Accounts whose first host this is">
                    <b className="text-foreground font-semibold">{count(host.firstChoiceOf)}</b> chose it first
                </span>
                <span title="Accounts that list it">
                    <b className="text-foreground font-semibold">{count(host.listedBy)}</b> list it
                </span>
            </span>
            <span className="flex flex-wrap gap-1.5">
                {host.countries.map((c) => (
                    <Chip key={c}>{countryName(c)}</Chip>
                ))}
                {host.offers.includes("relay") ? <Chip tone="good">relay</Chip> : <Chip title="This host does not connect two devices that cannot reach each other.">no relay</Chip>}
                {host.producer && <Chip>producer</Chip>}
                {!host.inNetwork && <Chip title="Not under Psinet's own domain: an app contacts it only after you allow it.">outside Psinet</Chip>}
            </span>
        </button>
    );
};

export const Browse = () => {
    const [sort, setSort] = useState<Sort>("first-choice");
    const [country, setCountry] = useState("");
    const hosts = useHosts(sort, country);
    const measure = useMeasure();
    const inNetwork = (hosts.data ?? []).filter((h) => h.inNetwork && h.verified).map((h) => h.account);
    return (
        <div>
            <h1 className="text-2xl font-semibold">Hosts</h1>
            <p className="text-muted-foreground mt-1 mb-4 max-w-[68ch]">
                A host runs nodes for Psinet and can keep your files, hold your mail while you are away and connect you to people. Every host serves the same apps and the same accounts.
            </p>
            <div className="mb-2 flex flex-wrap items-center gap-2">
                <select aria-label="Order" className={select} value={sort} onChange={(e) => setSort(e.target.value as Sort)}>
                    {SORTS.map(([value, words]) => (
                        <option key={value} value={value}>
                            {words}
                        </option>
                    ))}
                </select>
                <select aria-label="Country" className={select} value={country} onChange={(e) => setCountry(e.target.value)}>
                    <option value="">Any country</option>
                    {Object.keys(COUNTRY).map((c) => (
                        <option key={c} value={c}>
                            {COUNTRY[c]}
                        </option>
                    ))}
                </select>
                <Button
                    variant="outline"
                    size="lg"
                    className="narrow:h-11 narrow:w-full"
                    disabled={measure.isPending || !inNetwork.length}
                    onClick={() => measure.mutate(inNetwork, { onSuccess: () => setSort("speed") })}
                >
                    <Gauge /> {measure.isPending ? "Measuring…" : "Measure speed"}
                </Button>
            </div>
            <p className="text-muted-foreground mb-4 max-w-[80ch] text-sm">
                Measuring contacts each host of Psinet, so each sees your internet address. It runs only when you press it. A host outside Psinet is measured from its own page, after you allow it.
                Countries are what each host says; nobody checks them.
            </p>
            {hosts.isPending ? (
                <Waiting />
            ) : hosts.isError ? (
                <Failed error={hosts.error} again={() => hosts.refetch()} />
            ) : hosts.data.length === 0 ? (
                <div className="text-muted-foreground py-16 text-center">{country ? `No host says it has nodes in ${countryName(country)}.` : "No host has registered on Psinet yet."}</div>
            ) : (
                <div className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3 narrow:grid-cols-1">
                    {hosts.data.map((host) => (
                        <Card key={host.account} host={host} measuring={measure.isPending && inNetwork.includes(host.account)} />
                    ))}
                </div>
            )}
        </div>
    );
};
