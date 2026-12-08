import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Link } from "react-router-dom";

import { formatClock, formatNumber } from "@/lib/format";
import { fetchBlockMerkleEvents, fetchMerkleEventBlocks } from "@/lib/queries";

import { AccountLink } from "@/components/account-link";
import { EmptyState } from "@/components/empty-state";
import { Hash } from "@/components/hash";
import { MerkleEventsNotice } from "@/components/merkle-events-notice";
import { PageHeader, Panel } from "@/components/page-header";
import { ScanRange } from "@/components/scan-range";
import { TimeAgo } from "@/components/time-ago";

import { Skeleton } from "@shared/shadcn/ui/skeleton";

export const MerkleEventsPage = () => {
    const [before, setBefore] = useState<number | undefined>(undefined);
    const found = useQuery({
        queryKey: ["blocks", "merkle-events", before ?? "latest"],
        queryFn: () => fetchMerkleEventBlocks(before),
        refetchInterval: before === undefined ? 10_000 : false,
    });
    const blocks = found.data?.blocks ?? [];
    // Whether the list can be had at all, asked of the newest such block
    const probe = blocks[0]?.blockNum;
    const list = useQuery({
        queryKey: ["block", probe, "merkle-events"],
        queryFn: () => fetchBlockMerkleEvents(probe!),
        enabled: probe !== undefined,
        staleTime: 60_000,
    });
    const reason =
        typeof list.data === "string"
            ? list.data
            : list.data
              ? ("listed" as const)
              : undefined;

    return (
        <div className="flex flex-col gap-4">
            <PageHeader
                title="Merkle events"
                description="Messages this chain commits to so that they can be proved to another chain"
            />

            <Panel title="What is shown" bodyClassName="p-4">
                <MerkleEventsNotice reason={reason} />
            </Panel>

            <Panel
                title={`Blocks with merkle events (${blocks.length})`}
                description="Blocks whose header has an event root"
                actions={
                    <ScanRange
                        scanned={found.data?.scanned}
                        latest={before === undefined}
                        onOlder={setBefore}
                        onLatest={() => setBefore(undefined)}
                    />
                }
            >
                {found.isPending ? (
                    <Skeleton className="m-4 h-24" />
                ) : found.isError ? (
                    <div className="text-destructive p-6 text-sm">
                        {(found.error as Error).message}
                    </div>
                ) : blocks.length === 0 ? (
                    <EmptyState>
                        No merkle event was emitted in the blocks looked at
                    </EmptyState>
                ) : (
                    <div className="scrollbar-thin overflow-x-auto">
                        <table className="w-full text-[13px]">
                            <thead className="bg-muted/30 border-b">
                                <tr className="text-muted-foreground text-left text-[11px] tracking-wider uppercase">
                                    <th className="h-8 px-3 font-medium">Block</th>
                                    <th className="h-8 px-3 font-medium">Age</th>
                                    <th className="h-8 px-3 font-medium">Time</th>
                                    <th className="h-8 px-3 font-medium">Provider</th>
                                    <th className="h-8 px-3 font-medium">Event root</th>
                                </tr>
                            </thead>
                            <tbody>
                                {blocks.map((b) => (
                                    <tr
                                        key={b.id}
                                        className="hover:bg-accent/40 border-b last:border-b-0"
                                    >
                                        <td className="px-3 py-1.5">
                                            <Link
                                                to={`/blocks/${b.blockNum}`}
                                                className="text-primary font-mono font-medium tabular-nums hover:underline"
                                            >
                                                {formatNumber(b.blockNum)}
                                            </Link>
                                        </td>
                                        <td className="text-muted-foreground px-3 py-1.5">
                                            <TimeAgo time={b.time} />
                                        </td>
                                        <td className="text-muted-foreground px-3 py-1.5 font-mono text-xs">
                                            {formatClock(b.time)}
                                        </td>
                                        <td className="px-3 py-1.5">
                                            <AccountLink name={b.producer} />
                                        </td>
                                        <td className="px-3 py-1.5">
                                            <Hash value={b.eventMerkleRoot} head={12} tail={10} />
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
