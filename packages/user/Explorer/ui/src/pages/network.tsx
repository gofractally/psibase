import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { Bar, BarChart, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";


import {
    formatDuration,
    formatNumber,
    formatSeconds,
    formatTime,
    parseChainTime,
} from "@/lib/format";
import { fetchBlock } from "@/lib/queries";
import { GENESIS_BLOCK } from "@/lib/types";
import { useLiveChain, useNow } from "@/store/use-live-chain";

import { AccountName } from "@/components/account-name";
import { Hash } from "@/components/hash";
import { StatusDot } from "@/components/live-indicator";
import { KeyValue, PageHeader, Panel } from "@/components/page-header";
import { StatCard } from "@/components/stat-card";
import { TimeAgo } from "@/components/time-ago";

import { useBranding } from "@shared/hooks/use-branding";

export const NetworkPage = () => {
    const { head, stats, status, updatedAt, error } = useLiveChain();
    const now = useNow();

    const networkName = useBranding();
    const genesis = useQuery({
        queryKey: ["block", GENESIS_BLOCK],
        queryFn: () => fetchBlock(GENESIS_BLOCK),
        staleTime: Infinity,
    });
    const genesisAt = genesis.data?.header.time;

    const genesisTime = genesisAt ? parseChainTime(genesisAt).getTime() : null;
    const chainAge = genesisTime ? (now - genesisTime) / 1000 : null;
    const totalBlocks = head ? head.blockNum - GENESIS_BLOCK + 1 : null;
    const blocksPerDay = stats.avgInterval > 0 ? Math.round(86400 / stats.avgInterval) : null;

    // Block interval histogram
    const buckets = new Map<string, number>();
    for (const p of stats.series) {
        if (p.interval === null) continue;
        const key =
            p.interval < 0.75 ? "<0.75" :
            p.interval < 1.25 ? "1s" :
            p.interval < 1.75 ? "1.5s" :
            p.interval < 2.5 ? "2s" :
            p.interval < 5 ? "2–5s" : ">5s";
        buckets.set(key, (buckets.get(key) ?? 0) + 1);
    }
    const order = ["<0.75", "1s", "1.5s", "2s", "2–5s", ">5s"];
    const histogram = order.filter((k) => buckets.has(k)).map((k) => ({ bucket: k, count: buckets.get(k)! }));

    return (
        <div className="flex flex-col gap-4">
            <PageHeader
                title={networkName.data ? `Network: ${networkName.data}` : "Network"}
                description="Network identity, consensus term and commit, and health"
            />

            <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
                <StatCard
                    label="Network age"
                    accent="var(--chart-2)"
                    value={chainAge !== null ? formatDuration(chainAge) : "—"}
                    sub={genesisAt ? `since ${formatTime(genesisAt)}` : genesis.isPending ? "loading…" : ""}
                />
                <StatCard
                    label="Blocks"
                    accent="var(--chart-3)"
                    value={totalBlocks !== null ? formatNumber(totalBlocks) : "—"}
                    sub={blocksPerDay ? `≈ ${formatNumber(blocksPerDay)} per day at current pace` : ""}
                />
                <StatCard
                    label="Block interval"
                    accent="var(--chart-1)"
                    value={formatSeconds(stats.avgInterval)}
                    sub={`p50 ${formatSeconds(stats.medianInterval)} · max ${formatSeconds(stats.maxInterval, 1)}`}
                />
                <StatCard
                    label="Explorer feed"
                    accent={status === "live" ? "var(--chart-2)" : "var(--destructive)"}
                    value={
                        <span className="flex items-center gap-2 capitalize">
                            <StatusDot /> {status}
                        </span>
                    }
                    sub={updatedAt ? <>updated <TimeAgo time={updatedAt} tooltip={false} /></> : "…"}
                />
            </div>

            <div className="grid gap-4 xl:grid-cols-2">
                <Panel title="Identity">
                    <KeyValue label="Network name">{networkName.data || <span className="text-muted-foreground">unset</span>}</KeyValue>
                    <KeyValue label="Network ID">
                        {genesis.data ? <Hash value={genesis.data.id} full /> : <span className="text-muted-foreground text-xs">unavailable</span>}
                    </KeyValue>
                    <KeyValue label="Head block">
                        {head ? (
                            <span className="flex items-center gap-2 font-mono text-xs">
                                <span className="flex min-w-0 flex-wrap items-center gap-2">
                                    #{formatNumber(head.blockNum)}
                                    <span className="text-muted-foreground">by</span>
                                    <AccountName name={head.producer} />
                                </span>
                                <span className="text-muted-foreground ml-auto shrink-0">
                                    <TimeAgo time={head.time} />
                                </span>
                            </span>
                        ) : "—"}
                    </KeyValue>
                    <KeyValue label="Genesis block">
                        {genesisAt ? (
                            <span className="flex flex-wrap items-center gap-2 font-mono text-xs">
                                <Link to={`/blocks/${GENESIS_BLOCK}`} className="text-primary hover:underline">
                                    #{GENESIS_BLOCK}
                                </Link>
                                <span>{formatTime(genesisAt)}</span>
                            </span>
                        ) : "—"}
                    </KeyValue>
                </Panel>

                <Panel title="Consensus">
                    <KeyValue label="Term">{head?.term ?? "—"}</KeyValue>
                    <KeyValue label="Commit">
                        {head ? (
                            <span className="font-mono text-xs">
                                #{formatNumber(head.commitNum)}{" "}
                                <span className={stats.commitLag === 0 ? "text-emerald-500" : "text-amber-500"}>
                                    ({stats.commitLag === 0 ? "caught up" : `${stats.commitLag} behind head`})
                                </span>
                            </span>
                        ) : "—"}
                    </KeyValue>
                    {error && (
                        <KeyValue label="Feed error">
                            <span className="text-destructive text-xs">{error}</span>
                        </KeyValue>
                    )}
                </Panel>
            </div>

            <Panel title="Block interval distribution" description={`Last ${formatNumber(stats.windowBlocks)} blocks`} bodyClassName="p-3">
                <div className="h-48">
                    <ResponsiveContainer width="100%" height="100%">
                        <BarChart data={histogram} margin={{ top: 8, right: 8, bottom: 0, left: -20 }}>
                            <XAxis dataKey="bucket" tick={{ fontSize: 11, fill: "var(--muted-foreground)" }} axisLine={false} tickLine={false} />
                            <YAxis tick={{ fontSize: 10, fill: "var(--muted-foreground)" }} axisLine={false} tickLine={false} allowDecimals={false} />
                            <Tooltip
                                cursor={{ fill: "var(--muted)", opacity: 0.35 }}
                                contentStyle={{ background: "var(--popover)", border: "1px solid var(--border)", borderRadius: 8, fontSize: 12 }}
                                itemStyle={{ color: "var(--foreground)" }}
                            />
                            <Bar dataKey="count" name="Blocks" fill="var(--chart-2)" radius={[4, 4, 0, 0]} isAnimationActive={false} />
                        </BarChart>
                    </ResponsiveContainer>
                </div>
            </Panel>
        </div>
    );
};
