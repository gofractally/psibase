import { useQuery } from "@tanstack/react-query";
import {
    Boxes,
    Gauge,
    HardDrive,
    Radio,
    ShieldCheck,
    Timer,
    Waypoints,
} from "lucide-react";
import { Link } from "react-router-dom";

import {
    formatBytes,
    formatDuration,
    formatNumber,
    formatSeconds,
} from "@/lib/format";
import { useProducersInfo } from "@/hooks/use-producers-info";
import { fetchNetworkName } from "@/lib/queries";
import { useLiveChain } from "@/store/use-live-chain";

import { AccountLink } from "@/components/account-link";
import { BlockStrip } from "@/components/block-strip";
import { BlocksTable } from "@/components/blocks-table";
import { BlockActivityChart } from "@/components/charts/block-activity-chart";
import { DocLabel } from "@/components/doc-link";
import { Panel } from "@/components/page-header";
import { ProducerRing } from "@/components/producer-ring";
import { StatCard } from "@/components/stat-card";
import { DOC_PATHS, consensusDocPath } from "@/lib/docs";

import { Button } from "@shared/shadcn/ui/button";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

export const DashboardPage = () => {
    const state = useLiveChain();
    const { blocks, head, stats, status } = state;

    const {
        query: { data: producersInfo },
        nobody,
    } = useProducersInfo({ refetchInterval: 15_000 });
    const { data: networkName } = useQuery({
        queryKey: ["branding", "name"],
        queryFn: fetchNetworkName,
        staleTime: Infinity,
    });

    const producerNames = producersInfo?.producers.map((p) => p.name) ?? [];
    const latestBlocks = blocks.slice(-10).reverse();
    const intervals = stats.series
        .map((p) => p.interval)
        .filter((v): v is number => v !== null)
        .slice(-60);
    const sizeSpark = stats.series.slice(-60).map((p) => p.size);
    const activeProducers = stats.producers.length;

    return (
        <div className="flex flex-col gap-4">
            <div className="grid-bg -mx-4 -mt-4 px-4 pt-6 pb-2 md:-mx-6 md:-mt-6 md:px-6">
                <div className="flex flex-col gap-1 sm:flex-row sm:items-end sm:justify-between">
                    <div>
                        <div className="text-muted-foreground text-[11px] font-medium tracking-[0.2em] uppercase">
                            {networkName || "psibase"} · live explorer
                        </div>
                        <h1 className="text-3xl font-semibold tracking-tight">
                            Network overview
                        </h1>
                    </div>
                    <div className="text-muted-foreground text-xs">
                        Window: last {formatNumber(stats.windowBlocks)} blocks ·{" "}
                        {formatDuration(stats.windowSeconds)}
                    </div>
                </div>

                <div className="mt-4 grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-6">
                    <StatCard
                        label="Head block"
                        icon={Boxes}
                        accent="var(--chart-2)"
                        value={
                            head ? (
                                <Link
                                    to={`/blocks/${head.blockNum}`}
                                    key={head.blockNum}
                                    className="flash-value font-mono hover:underline"
                                >
                                    #{formatNumber(head.blockNum)}
                                </Link>
                            ) : (
                                <Skeleton className="h-7 w-24" />
                            )
                        }
                        sub={
                            head ? (
                                <>
                                    produced by{" "}
                                    <AccountLink
                                        name={head.producer}
                                        dot={false}
                                        mono={false}
                                        className="text-xs"
                                    />
                                </>
                            ) : (
                                status
                            )
                        }
                    />
                    <StatCard
                        label="Block time"
                        icon={Timer}
                        accent="var(--chart-3)"
                        value={formatSeconds(stats.avgInterval)}
                        sub={`median ${formatSeconds(stats.medianInterval)} · max ${formatSeconds(stats.maxInterval, 1)}`}
                        spark={intervals}
                    />
                    <StatCard
                        label="Block size"
                        icon={HardDrive}
                        accent="var(--chart-1)"
                        value={formatBytes(Math.round(stats.sizes.avgBytes))}
                        sub={`largest ${formatBytes(stats.sizes.maxBytes)} · ${formatBytes(Math.round(stats.sizes.bytesPerSecond))}/s`}
                        spark={sizeSpark}
                    />
                    <StatCard
                        label="Merkle events"
                        icon={Waypoints}
                        accent="var(--chart-4)"
                        value={
                            <Link to="/merkle-events" className="hover:underline">
                                {formatNumber(stats.eventBlocks)}
                            </Link>
                        }
                        sub="blocks in window with an event root"
                    />
                    <StatCard
                        label={
                            <DocLabel
                                path={consensusDocPath(producersInfo?.mode)}
                                topic={producersInfo?.mode ?? "consensus"}
                            >
                                Providers
                            </DocLabel>
                        }
                        icon={Radio}
                        accent="var(--chart-5)"
                        value={
                            producersInfo
                                ? producersInfo.producers.length
                                : activeProducers || "—"
                        }
                        sub={
                            producersInfo
                                ? `${producersInfo.mode} consensus · ${activeProducers} active in window`
                                : nobody
                                  ? `${activeProducers} active in window · sign in to see the set`
                                  : "loading consensus…"
                        }
                    />
                    <StatCard
                        label={
                            <DocLabel path={DOC_PATHS.peerConsensus} topic="block finality">
                                Finality
                            </DocLabel>
                        }
                        icon={ShieldCheck}
                        accent="var(--chart-2)"
                        value={
                            stats.commitLag === 0 ? (
                                <span className="text-emerald-500">Instant</span>
                            ) : (
                                `${stats.commitLag} blocks`
                            )
                        }
                        sub={`commit #${formatNumber(head?.commitNum ?? 0)} · term ${stats.term}`}
                    />
                </div>
            </div>

            <Panel
                title="Network heartbeat"
                description="One cell per block, colored by provider; height shows the size of the block"
                actions={
                    <div className="text-muted-foreground flex items-center gap-3 text-[11px]">
                        {stats.producers.slice(0, 4).map((p) => (
                            <span key={p.name} className="inline-flex items-center gap-1">
                                <span
                                    className="size-2 rounded-sm"
                                    style={{ backgroundColor: `hsl(${hue(p.name)} 80% 60%)` }}
                                />
                                {p.name}
                            </span>
                        ))}
                    </div>
                }
                bodyClassName="px-4 py-3"
            >
                {stats.series.length ? (
                    <BlockStrip series={stats.series} count={120} />
                ) : (
                    <Skeleton className="h-14 w-full" />
                )}
            </Panel>

            <div className="grid gap-4 xl:grid-cols-3">
                <Panel
                    title="Blocks"
                    description="Size of each block (bars) and time since the block before it (line)"
                    className="xl:col-span-2"
                    bodyClassName="px-2 pt-3 pb-1"
                >
                    {stats.series.length > 1 ? (
                        <BlockActivityChart series={stats.series.slice(-180)} height={260} />
                    ) : (
                        <Skeleton className="m-2 h-[240px]" />
                    )}
                </Panel>
                <Panel
                    title="Provider network"
                    description="Live view of the infrastructure providers"
                    actions={
                        <Button asChild variant="ghost" size="sm" className="h-7 text-xs">
                            <Link to="/providers">Details</Link>
                        </Button>
                    }
                    bodyClassName="flex items-center justify-center p-3"
                >
                    <ProducerRing
                        producers={producerNames}
                        stats={stats.producers}
                        head={head}
                        mode={producersInfo?.mode}
                        size={340}
                        className="w-full max-w-[340px]"
                    />
                </Panel>
            </div>

            <Panel
                title="Latest blocks"
                actions={
                    <Button asChild variant="ghost" size="sm" className="h-7 text-xs">
                        <Link to="/blocks">View all</Link>
                    </Button>
                }
            >
                <BlocksTable blocks={latestBlocks} compact />
            </Panel>

            <div className="text-muted-foreground flex items-center gap-2 text-[11px]">
                <Gauge className="size-3.5" />
                Figures are worked out on this page from the headers and sizes of recent blocks. Explorer does not show what is inside a block.
            </div>
        </div>
    );
};

const hue = (label: string) => {
    let hash = 0;
    for (let i = 0; i < label.length; i++) hash = (hash * 31 + label.charCodeAt(i)) | 0;
    return Math.abs(hash) % 360;
};
