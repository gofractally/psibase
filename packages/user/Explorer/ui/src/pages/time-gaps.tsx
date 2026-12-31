import { useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { Link } from "react-router-dom";

import { formatClock, formatNumber, formatSeconds } from "@/lib/format";
import { fetchTimeGaps } from "@/lib/queries";
import { useChainStats, useRereadWithChain } from "@/store/use-live-chain";

import { AccountName } from "@/components/account-name";
import { BlockActivityChart } from "@/components/charts/block-activity-chart";
import { EmptyState } from "@/components/empty-state";
import { PageHeader, Panel } from "@/components/page-header";
import { ScanRange } from "@/components/scan-range";
import { StatCard } from "@/components/stat-card";
import { TimeAgo } from "@/components/time-ago";

import { Skeleton } from "@shared/shadcn/ui/skeleton";

export const TimeGapsPage = () => {
    const stats = useChainStats();
    const [before, setBefore] = useState<number | undefined>(undefined);
    const [byLength, setByLength] = useState(false);
    const found = useQuery({
        queryKey: ["blocks", "time-gaps", before ?? "latest"],
        queryFn: () => fetchTimeGaps(before),
    });
    useRereadWithChain(found.refetch, before === undefined);
    const data = found.data;
    const gaps = useMemo(() => {
        const list = [...(data?.gaps ?? [])];
        if (byLength) list.sort((a, b) => b.gapMs - a.gapMs);
        return list;
    }, [data, byLength]);
    const missed = (data?.gaps ?? []).reduce((n, g) => n + g.missedBlocks, 0);

    return (
        <div className="flex flex-col gap-4">
            <PageHeader
                title="Time gaps"
                description="How regularly blocks arrive, from the times in their headers"
            />

            <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
                <StatCard
                    label="Usual interval"
                    accent="var(--chart-2)"
                    value={data ? formatSeconds(data.usualIntervalMs / 1000) : "—"}
                    sub="between most blocks looked at"
                />
                <StatCard
                    label="Late blocks"
                    accent="var(--chart-5)"
                    value={data ? formatNumber(data.total) : "—"}
                    sub="came at least one and a half intervals after the block before"
                />
                <StatCard
                    label="Blocks that did not come"
                    accent="var(--chart-4)"
                    value={data ? formatNumber(missed) : "—"}
                    sub="would have fit in the gaps at the usual interval"
                />
                <StatCard
                    label="Longest gap"
                    accent="var(--chart-1)"
                    value={data ? formatSeconds(data.longestMs / 1000, 1) : "—"}
                    sub="in the blocks looked at"
                />
            </div>

            <Panel
                title="Recent blocks"
                description="Time since the block before (line) and block size (bars), newest on the right"
                bodyClassName="px-2 pt-3 pb-1"
            >
                {stats.series.length > 1 ? (
                    <BlockActivityChart series={stats.series.slice(-300)} height={220} />
                ) : (
                    <Skeleton className="m-2 h-[200px]" />
                )}
            </Panel>

            <Panel
                title={`Late blocks (${data ? formatNumber(data.total) : "…"})`}
                description={
                    data && data.total > data.gaps.length
                        ? `The ${formatNumber(data.gaps.length)} longest are listed`
                        : "Blocks that came later than the usual interval"
                }
                actions={
                    <div className="flex flex-wrap items-center gap-2">
                        <label className="text-muted-foreground flex items-center gap-1.5 text-xs">
                            <input
                                type="checkbox"
                                checked={byLength}
                                onChange={(e) => setByLength(e.target.checked)}
                            />
                            Longest first
                        </label>
                        <ScanRange
                            scanned={data?.scanned}
                            latest={before === undefined}
                            onOlder={setBefore}
                            onLatest={() => setBefore(undefined)}
                        />
                    </div>
                }
            >
                {found.isPending ? (
                    <Skeleton className="m-4 h-24" />
                ) : found.isError ? (
                    <div className="text-destructive p-6 text-sm">
                        {(found.error as Error).message}
                    </div>
                ) : gaps.length === 0 ? (
                    <EmptyState>Every block looked at came on time</EmptyState>
                ) : (
                    <div className="scrollbar-thin max-h-[640px] overflow-auto">
                        <table className="w-full text-[13px]">
                            <thead className="bg-muted/30 border-b">
                                <tr className="text-muted-foreground text-left text-[11px] tracking-wider uppercase">
                                    <th className="h-8 px-3 font-medium">Block</th>
                                    <th className="h-8 px-3 font-medium">Age</th>
                                    <th className="h-8 px-3 font-medium">Time</th>
                                    <th className="h-8 px-3 text-right font-medium">Gap</th>
                                    <th className="h-8 px-3 text-right font-medium">Blocks that did not come</th>
                                    <th className="h-8 px-3 font-medium">Produced by</th>
                                    <th className="h-8 px-3 font-medium">Block before by</th>
                                </tr>
                            </thead>
                            <tbody>
                                {gaps.map((g) => (
                                    <tr
                                        key={g.blockNum}
                                        className="hover:bg-accent/40 border-b last:border-b-0"
                                    >
                                        <td className="px-3 py-1.5">
                                            <Link
                                                to={`/blocks/${g.blockNum}`}
                                                className="text-primary font-mono font-medium tabular-nums hover:underline"
                                            >
                                                {formatNumber(g.blockNum)}
                                            </Link>
                                        </td>
                                        <td className="text-muted-foreground px-3 py-1.5">
                                            <TimeAgo time={g.time} />
                                        </td>
                                        <td className="text-muted-foreground px-3 py-1.5 font-mono text-xs">
                                            {formatClock(g.previousTime)} → {formatClock(g.time)}
                                        </td>
                                        <td className="px-3 py-1.5 text-right font-mono tabular-nums">
                                            {formatSeconds(g.gapMs / 1000, 1)}
                                        </td>
                                        <td className="px-3 py-1.5 text-right font-mono tabular-nums">
                                            {formatNumber(g.missedBlocks)}
                                        </td>
                                        <td className="px-3 py-1.5">
                                            <AccountName name={g.producer} />
                                        </td>
                                        <td className="px-3 py-1.5">
                                            <AccountName name={g.previousProducer} />
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
            </Panel>

            <p className="text-muted-foreground text-[11px]">
                A block is late when a producer was due and no block came in
                time. Which producer was due cannot be told from the headers.
            </p>
        </div>
    );
};
