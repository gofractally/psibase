import { useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { Link } from "react-router-dom";

import type { ConsensusChange } from "@/lib/types";

import { formatClock, formatNumber } from "@/lib/format";
import { useProducersInfo } from "@/hooks/use-producers-info";
import { fetchConsensusChanges } from "@/lib/queries";
import { useHead } from "@/store/use-live-chain";

import { AccountLink } from "@/components/account-link";
import { DocLabel } from "@/components/doc-link";
import { EmptyState } from "@/components/empty-state";
import { KeyValue, PageHeader, Panel } from "@/components/page-header";
import { ProducersSignIn } from "@/components/producers-sign-in";
import { ScanRange } from "@/components/scan-range";
import { StatCard } from "@/components/stat-card";
import { TimeAgo } from "@/components/time-ago";
import { DOC_PATHS, consensusDocPath } from "@/lib/docs";

import { Badge } from "@shared/shadcn/ui/badge";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const KIND_LABEL: Record<ConsensusChange["kind"], string> = {
    announced: "Change announced",
    activated: "Change took effect",
    term: "New term",
};

const modeOf = (change: ConsensusChange) =>
    change.newConsensus?.data.cft
        ? "CFT"
        : change.newConsensus?.data.bft
          ? "BFT"
          : null;

const producersOf = (change: ConsensusChange) =>
    change.newConsensus?.data.cft ?? change.newConsensus?.data.bft ?? [];

export const ConsensusPage = () => {
    const head = useHead();
    const [before, setBefore] = useState<number | undefined>(undefined);
    const [showTerms, setShowTerms] = useState(true);

    const { query: producers, nobody } = useProducersInfo({
        refetchInterval: 15_000,
    });
    const found = useQuery({
        queryKey: ["blocks", "consensus-changes", before ?? "latest"],
        queryFn: () => fetchConsensusChanges(before),
        refetchInterval: before === undefined ? 10_000 : false,
    });

    const changes = useMemo(
        () =>
            (found.data?.changes ?? []).filter(
                (c) => showTerms || c.kind !== "term",
            ),
        [found.data, showTerms],
    );
    const info = producers.data;
    const lag = head ? head.blockNum - head.commitNum : null;

    return (
        <div className="flex flex-col gap-4">
            <PageHeader
                title="Consensus"
                description="Who produces blocks, how they agree, and when that changed"
            />

            <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
                <StatCard
                    label={
                        <DocLabel
                            path={consensusDocPath(info?.mode)}
                            topic={info?.mode ?? "consensus modes"}
                        >
                            Mode
                        </DocLabel>
                    }
                    accent="var(--chart-2)"
                    value={info?.mode ?? "—"}
                    sub={
                        info
                            ? `${info.producers.length} producer${info.producers.length === 1 ? "" : "s"}`
                            : nobody
                              ? "sign in to see"
                              : "loading…"
                    }
                />
                <StatCard
                    label="Head block"
                    accent="var(--chart-1)"
                    value={head ? `#${formatNumber(head.blockNum)}` : "—"}
                    sub={head ? `term ${head.term}` : undefined}
                />
                <StatCard
                    label={
                        <DocLabel path={DOC_PATHS.peerConsensus} topic="block finality">
                            Last irreversible block
                        </DocLabel>
                    }
                    accent="var(--chart-3)"
                    value={
                        head ? (
                            <Link
                                to={`/blocks/${head.commitNum}`}
                                className="font-mono hover:underline"
                            >
                                #{formatNumber(head.commitNum)}
                            </Link>
                        ) : (
                            "—"
                        )
                    }
                    sub={
                        lag === null
                            ? undefined
                            : lag === 0
                              ? "the head itself"
                              : `${formatNumber(lag)} behind the head`
                    }
                />
                <StatCard
                    label={
                        <DocLabel path={DOC_PATHS.jointConsensus} topic="joint consensus">
                            Change in progress
                        </DocLabel>
                    }
                    accent="var(--chart-5)"
                    value={info ? (info.nextMode ? "Yes" : "No") : "—"}
                    sub={
                        info?.nextMode
                            ? `announced in #${formatNumber(info.jointStart ?? 0)}; old and new producers both have to agree until it takes effect`
                            : nobody
                              ? "sign in to see"
                              : "no change of producers or mode is waiting"
                    }
                />
            </div>

            {nobody ? (
                <Panel title="Producers">
                    <ProducersSignIn />
                </Panel>
            ) : (
                <div className="grid gap-4 xl:grid-cols-2">
                    <Panel title="Producers now">
                        <KeyValue label="Mode">{info?.mode ?? "—"}</KeyValue>
                        <KeyValue label="Producers">
                            <div className="flex flex-wrap gap-2">
                                {(info?.producers ?? []).map((p) => (
                                    <AccountLink key={p.name} name={p.name} />
                                ))}
                            </div>
                        </KeyValue>
                    </Panel>
                    <Panel title="Producers after the change in progress">
                        {info?.nextMode ? (
                            <>
                                <KeyValue label="Mode">{info.nextMode}</KeyValue>
                                <KeyValue label="Producers">
                                    <div className="flex flex-wrap gap-2">
                                        {info.nextProducers.map((p) => (
                                            <AccountLink key={p.name} name={p.name} />
                                        ))}
                                    </div>
                                </KeyValue>
                                <KeyValue label="Announced in">
                                    {info.jointStart ? (
                                        <Link
                                            to={`/blocks/${info.jointStart}`}
                                            className="text-primary font-mono hover:underline"
                                        >
                                            #{formatNumber(info.jointStart)}
                                        </Link>
                                    ) : (
                                        "—"
                                    )}
                                </KeyValue>
                            </>
                        ) : (
                            <EmptyState>No change is in progress</EmptyState>
                        )}
                    </Panel>
                </div>
            )}

            <Panel
                title={`Changes (${changes.length})`}
                description="Read from block headers, newest first"
                actions={
                    <div className="flex flex-wrap items-center gap-2">
                        <label className="text-muted-foreground flex items-center gap-1.5 text-xs">
                            <input
                                type="checkbox"
                                checked={showTerms}
                                onChange={(e) => setShowTerms(e.target.checked)}
                            />
                            New terms
                        </label>
                        <ScanRange
                            scanned={found.data?.scanned}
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
                ) : changes.length === 0 ? (
                    <EmptyState>
                        Nothing about consensus changed in the blocks looked at
                    </EmptyState>
                ) : (
                    <div className="scrollbar-thin overflow-x-auto">
                        <table className="w-full text-[13px]">
                            <thead className="bg-muted/30 border-b">
                                <tr className="text-muted-foreground text-left text-[11px] tracking-wider uppercase">
                                    <th className="h-8 px-3 font-medium">Block</th>
                                    <th className="h-8 px-3 font-medium">Age</th>
                                    <th className="h-8 px-3 font-medium">Time</th>
                                    <th className="h-8 px-3 font-medium">What changed</th>
                                    <th className="h-8 px-3 font-medium">Details</th>
                                    <th className="h-8 px-3 font-medium">Block by</th>
                                </tr>
                            </thead>
                            <tbody>
                                {changes.map((c) => (
                                    <tr
                                        key={`${c.blockNum}-${c.kind}`}
                                        className="hover:bg-accent/40 border-b align-top last:border-b-0"
                                    >
                                        <td className="px-3 py-1.5">
                                            <Link
                                                to={`/blocks/${c.blockNum}`}
                                                className="text-primary font-mono font-medium tabular-nums hover:underline"
                                            >
                                                {formatNumber(c.blockNum)}
                                            </Link>
                                        </td>
                                        <td className="text-muted-foreground px-3 py-1.5 whitespace-nowrap">
                                            <TimeAgo time={c.time} />
                                        </td>
                                        <td className="text-muted-foreground px-3 py-1.5 font-mono text-xs whitespace-nowrap">
                                            {formatClock(c.time)}
                                        </td>
                                        <td className="px-3 py-1.5 whitespace-nowrap">
                                            <Badge
                                                variant="outline"
                                                className={
                                                    c.kind === "announced"
                                                        ? "text-amber-500"
                                                        : c.kind === "activated"
                                                          ? "text-emerald-500"
                                                          : "text-muted-foreground"
                                                }
                                            >
                                                {KIND_LABEL[c.kind]}
                                            </Badge>
                                        </td>
                                        <td className="px-3 py-1.5">
                                            {c.kind === "announced" ? (
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <span className="font-mono text-xs">
                                                        {modeOf(c) ?? "unknown"}
                                                    </span>
                                                    {producersOf(c).map((p) => (
                                                        <AccountLink key={p.name} name={p.name} />
                                                    ))}
                                                </div>
                                            ) : c.kind === "activated" ? (
                                                <span className="text-muted-foreground text-xs">
                                                    The announced producers and mode are now the
                                                    only ones in force
                                                </span>
                                            ) : (
                                                <span className="text-muted-foreground font-mono text-xs">
                                                    term {c.previousTerm ?? "?"} → {c.term}
                                                </span>
                                            )}
                                        </td>
                                        <td className="px-3 py-1.5">
                                            <AccountLink name={c.producer} />
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
            </Panel>
        </div>
    );
};
