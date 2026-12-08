import { useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, ChevronsRight } from "lucide-react";
import { Link, useParams } from "react-router-dom";

import {
    formatBytes,
    formatNumber,
    formatTime,
    formatUtc,
    pct,
} from "@/lib/format";
import { fetchBlock, fetchBlockMerkleEvents } from "@/lib/queries";
import { GENESIS_BLOCK } from "@/lib/types";
import { hasEventRoot } from "@/store/live-chain";
import { useHead } from "@/store/use-live-chain";

import { AccountLink } from "@/components/account-link";
import { DocLabel } from "@/components/doc-link";
import { Hash } from "@/components/hash";
import { KeyValue, PageHeader, Panel } from "@/components/page-header";
import { TimeAgo } from "@/components/time-ago";
import { MerkleEventsNotice } from "@/components/merkle-events-notice";
import { DOC_PATHS, consensusDocPath } from "@/lib/docs";

import { Badge } from "@shared/shadcn/ui/badge";
import { Button } from "@shared/shadcn/ui/button";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

export const BlockDetailPage = () => {
    const { blockNum: raw } = useParams();
    const blockNum = Number(raw);
    const head = useHead();

    const valid = Number.isInteger(blockNum) && blockNum >= 0;
    const future = valid && head !== null && blockNum > head.blockNum;

    const { data: block, isPending, error } = useQuery({
        queryKey: ["block", blockNum],
        queryFn: () => fetchBlock(blockNum),
        enabled: valid,
        // A block that hasn't arrived yet: keep polling until it exists.
        refetchInterval: (q) => (q.state.data === null ? 1000 : false),
        staleTime: Infinity,
    });

    const merkleEvents = useQuery({
        queryKey: ["block", blockNum, "merkle-events"],
        queryFn: () => fetchBlockMerkleEvents(blockNum),
        enabled: valid,
        staleTime: Infinity,
    });

    const nav = (
        <div className="flex items-center overflow-hidden rounded-md border">
            <Button
                asChild
                size="sm"
                variant="ghost"
                className="h-8 rounded-none"
                aria-label="Previous block"
            >
                <Link
                    to={`/blocks/${Math.max(GENESIS_BLOCK, blockNum - 1)}`}
                    aria-disabled={blockNum <= GENESIS_BLOCK}
                    className={blockNum <= GENESIS_BLOCK ? "pointer-events-none opacity-40" : ""}
                >
                    <ChevronLeft className="size-4" />
                </Link>
            </Button>
            <Button asChild size="sm" variant="ghost" className="h-8 rounded-none border-l" aria-label="Next block">
                <Link
                    to={`/blocks/${blockNum + 1}`}
                    className={head && blockNum >= head.blockNum ? "pointer-events-none opacity-40" : ""}
                >
                    <ChevronRight className="size-4" />
                </Link>
            </Button>
            <Button asChild size="sm" variant="ghost" className="h-8 rounded-none border-l" aria-label="Head block">
                <Link to={head ? `/blocks/${head.blockNum}` : "/blocks"}>
                    <ChevronsRight className="size-4" />
                </Link>
            </Button>
        </div>
    );

    if (!valid) {
        return <Notice title="Invalid block number" />;
    }

    if (isPending) {
        return (
            <div className="flex flex-col gap-4">
                <PageHeader title={`Block #${formatNumber(blockNum)}`} actions={nav} />
                <Skeleton className="h-64 w-full" />
            </div>
        );
    }

    if (error) {
        return (
            <div className="flex flex-col gap-4">
                <PageHeader title={`Block #${formatNumber(blockNum)}`} actions={nav} />
                <Notice title="Failed to load block">{(error as Error).message}</Notice>
            </div>
        );
    }

    if (!block) {
        return (
            <div className="flex flex-col gap-4">
                <PageHeader title={`Block #${formatNumber(blockNum)}`} actions={nav} />
                <Notice title={future ? "This block hasn't been produced yet" : "Block not found"}>
                    {future && head ? (
                        <>
                            Head is at #{formatNumber(head.blockNum)} —{" "}
                            {formatNumber(blockNum - head.blockNum)} blocks to go. This
                            page will update automatically when the block arrives.
                        </>
                    ) : (
                        "No block with this number exists in the block log."
                    )}
                </Notice>
            </div>
        );
    }

    const events = hasEventRoot(block.header);
    const isHead = head?.blockNum === block.header.blockNum;
    const lag = block.header.blockNum - block.header.commitNum;
    const nc = block.header.newConsensus;
    const ncProducers = nc?.data.cft ?? nc?.data.bft ?? [];
    const ncMode = nc?.data.cft ? "CFT" : nc?.data.bft ? "BFT" : null;

    return (
        <div className="flex flex-col gap-4">
            <PageHeader
                title={
                    <span className="flex items-center gap-3">
                        <span className="font-mono">Block #{formatNumber(block.header.blockNum)}</span>
                        {isHead && (
                            <Badge className="bg-emerald-500/15 text-emerald-500 hover:bg-emerald-500/15">
                                Head
                            </Badge>
                        )}
                        {lag === 0 ? (
                            <Badge variant="outline" className="text-muted-foreground">
                                Committed
                            </Badge>
                        ) : (
                            <Badge variant="outline" className="text-amber-500">
                                {lag} blocks from commit
                            </Badge>
                        )}
                    </span>
                }
                description={
                    <>
                        {formatTime(block.header.time)} ·{" "}
                        <TimeAgo time={block.header.time} tooltip={false} />
                    </>
                }
                actions={nav}
            />

            <div className="grid gap-4 xl:grid-cols-3">
                <Panel title="Summary" className="xl:col-span-2">
                    <KeyValue label="Block ID">
                        <Hash value={block.id} full />
                    </KeyValue>
                    <KeyValue label="Timestamp">
                        <span className="font-mono text-xs">{formatUtc(block.header.time)}</span>
                    </KeyValue>
                    <KeyValue label="Provider">
                        <AccountLink name={block.header.producer} />
                    </KeyValue>
                    <KeyValue label="Previous block">
                        {block.header.blockNum > GENESIS_BLOCK ? (
                            <Hash value={block.header.previous} full to={`/blocks/${block.header.blockNum - 1}`} />
                        ) : (
                            <span className="text-muted-foreground text-xs">None (genesis block)</span>
                        )}
                    </KeyValue>
                    <KeyValue label="Size">
                        <span className="tabular-nums">
                            {formatBytes(block.size)}
                            <span className="text-muted-foreground text-xs">
                                {" "}as this node stores it · header{" "}
                                {formatBytes(block.headerSize)} (
                                {pct(block.headerSize, block.size)}) · the rest{" "}
                                {formatBytes(block.size - block.headerSize)}
                            </span>
                        </span>
                    </KeyValue>
                    <KeyValue
                        label={
                            <DocLabel path={DOC_PATHS.peerConsensus} topic="term and commit">
                                Term / Commit
                            </DocLabel>
                        }
                    >
                        <span className="font-mono text-xs tabular-nums">
                            term {block.header.term} · commit #{formatNumber(block.header.commitNum)}
                        </span>
                    </KeyValue>
                </Panel>

                <Panel title="Roots and state">
                    <KeyValue label="Transactions hash" className="sm:grid-cols-1">
                        <Hash value={block.header.trxHash ?? ""} full />
                    </KeyValue>
                    <KeyValue label="Event root" className="sm:grid-cols-1">
                        <Hash value={block.header.eventMerkleRoot ?? ""} full />
                    </KeyValue>
                    <KeyValue label="Consensus state" className="sm:grid-cols-1">
                        <Hash value={block.header.consensusState ?? ""} full />
                    </KeyValue>
                    {block.header.previousDelta && (
                        <KeyValue label="State delta of the block before" className="sm:grid-cols-1">
                            <Hash value={block.header.previousDelta.id} full />
                            <span className="font-mono text-xs tabular-nums">
                                {formatNumber(Number(block.header.previousDelta.size))} bytes
                            </span>
                        </KeyValue>
                    )}
                </Panel>
            </div>

            {nc && (
                <Panel
                    title="Consensus change"
                    description="This block announces a new set of producers or a new mode. It takes effect once this block can no longer be undone."
                >
                    <KeyValue
                        label={
                            <DocLabel path={consensusDocPath(ncMode)} topic={ncMode ?? "consensus modes"}>
                                Mode
                            </DocLabel>
                        }
                    >
                        {ncMode ?? "unknown"}
                    </KeyValue>
                    <KeyValue label="Providers">
                        <div className="flex flex-wrap gap-2">
                            {ncProducers.map((p) => (
                                <AccountLink key={p.name} name={p.name} />
                            ))}
                        </div>
                    </KeyValue>
                    <KeyValue label="Auth services">
                        <div className="flex flex-col gap-1 font-mono text-xs">
                            {nc.services.map((s) => (
                                <span key={s.codeNum} className="flex flex-wrap items-center gap-2">
                                    <AccountLink name={s.codeNum} />
                                    <Hash value={s.codeHash} head={8} tail={8} />
                                    <span className="text-muted-foreground">
                                        vm {s.vmType}.{s.vmVersion}
                                    </span>
                                </span>
                            ))}
                        </div>
                    </KeyValue>
                    <KeyValue label="WASM config">
                        <span className="font-mono text-xs">
                            {nc.wasmConfig.numExecutionMemories} execution memories · max pages{" "}
                            {formatNumber(nc.wasmConfig.vmOptions.max_pages)} · max stack{" "}
                            {formatBytes(nc.wasmConfig.vmOptions.max_stack_bytes)}
                        </span>
                    </KeyValue>
                </Panel>
            )}

            <Panel
                title="Merkle events"
                description="Messages this chain commits to so that they can be proved to another chain"
            >
                <KeyValue label="Event root">
                    {events ? (
                        <Hash value={block.header.eventMerkleRoot ?? ""} full />
                    ) : (
                        <span className="text-muted-foreground text-xs">
                            None: no merkle event was emitted in this block
                        </span>
                    )}
                </KeyValue>
                {events && typeof merkleEvents.data === "object" && (
                    <>
                        <KeyValue label="Events">
                            <span className="tabular-nums">
                                {formatNumber(merkleEvents.data.count)}
                            </span>
                        </KeyValue>
                        <div className="scrollbar-thin overflow-x-auto border-t">
                            <table className="w-full text-[13px]">
                                <thead className="bg-muted/30 border-b">
                                    <tr className="text-muted-foreground text-left text-[11px] tracking-wider uppercase">
                                        <th className="h-8 px-3 font-medium">#</th>
                                        <th className="h-8 px-3 font-medium">Published by</th>
                                        <th className="h-8 px-3 font-medium">Key</th>
                                        <th className="h-8 px-3 font-medium">Message</th>
                                        <th className="h-8 px-3 font-medium">Leaf hash</th>
                                        <th className="h-8 px-3 font-medium">Proof kept until</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {merkleEvents.data.events.map((e) => (
                                        <tr key={e.event} className="border-b align-top last:border-b-0">
                                            <td className="px-3 py-1.5 font-mono text-xs tabular-nums">
                                                {e.event}
                                            </td>
                                            <td className="px-3 py-1.5">
                                                <AccountLink name={e.emitter} />
                                            </td>
                                            <td className="px-3 py-1.5 font-mono text-xs break-all">
                                                {e.key}
                                            </td>
                                            <td className="px-3 py-1.5 font-mono text-xs break-all">
                                                {e.value}
                                            </td>
                                            <td className="px-3 py-1.5">
                                                <Hash value={e.hash} head={10} tail={8} />
                                            </td>
                                            <td className="text-muted-foreground px-3 py-1.5 font-mono text-xs">
                                                {formatTime(e.expires)}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    </>
                )}
                {events && typeof merkleEvents.data !== "object" && (
                    <MerkleEventsNotice
                        className="border-t p-4"
                        reason={merkleEvents.data}
                    />
                )}
            </Panel>

            <p className="text-muted-foreground text-[11px]">
                Explorer shows a block's header and its size. It does not show
                the transactions inside a block.
            </p>
        </div>
    );
};

const Notice = ({ title, children }: { title: string; children?: React.ReactNode }) => (
    <div className="bg-card/70 rounded-xl border p-8 text-center">
        <div className="text-lg font-semibold">{title}</div>
        {children && <p className="text-muted-foreground mt-2 text-sm">{children}</p>}
    </div>
);
