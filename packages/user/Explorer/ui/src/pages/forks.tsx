import { GitFork } from "lucide-react";
import { Link } from "react-router-dom";

import { formatClock, formatNumber } from "@/lib/format";
import { useLiveChain } from "@/store/use-live-chain";

import { AccountLink } from "@/components/account-link";
import { EmptyState } from "@/components/empty-state";
import { Hash } from "@/components/hash";
import { PageHeader, Panel } from "@/components/page-header";
import { StatCard } from "@/components/stat-card";
import { TimeAgo } from "@/components/time-ago";

export const ForksPage = () => {
    const forks = useLiveChain((s) => s.forks);
    const since = useLiveChain((s) => s.watchingSince);
    const head = useLiveChain((s) => s.head);
    const lag = head ? head.blockNum - head.commitNum : null;

    return (
        <div className="flex flex-col gap-4">
            <PageHeader
                title="Forks"
                description="Blocks that were undone and replaced by others, as seen by this node"
            />

            <Panel title="What is shown" bodyClassName="p-4">
                <div className="text-muted-foreground text-xs leading-relaxed">
                    <p>
                        Sometimes a block is produced and then set aside
                        because the network settles on a different block at
                        the same height. Blocks at or below the last
                        irreversible block can no longer be set aside.
                    </p>
                    <p className="mt-2">
                        <span className="text-foreground font-medium">Shown today:</span>{" "}
                        replacements this page noticed while it was open, on
                        the node it is connected to. Another node, or this
                        page opened at another time, may have seen different
                        ones.
                    </p>
                    <p className="mt-2">
                        <span className="text-foreground font-medium">Not available yet:</span>{" "}
                        a record of the forks the node itself has seen. The
                        chain's history keeps only the blocks that were
                        adopted, and the node does not yet report the ones it
                        set aside.
                    </p>
                </div>
            </Panel>

            <div className="grid grid-cols-2 gap-3 md:grid-cols-3">
                <StatCard
                    label="Replacements seen"
                    icon={GitFork}
                    accent="var(--chart-5)"
                    value={formatNumber(forks.length)}
                    sub={
                        <>
                            since this page was opened, <TimeAgo time={since} />
                        </>
                    }
                />
                <StatCard
                    label="Blocks that can still be replaced"
                    accent="var(--chart-4)"
                    value={lag === null ? "—" : formatNumber(lag)}
                    sub="between the last irreversible block and the head"
                />
                <StatCard
                    label="Last irreversible block"
                    accent="var(--chart-2)"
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
                    sub={head ? `head #${formatNumber(head.blockNum)}` : undefined}
                />
            </div>

            <Panel
                title={`Replaced blocks (${forks.length})`}
                description="Seen by this page since it was opened"
            >
                {forks.length === 0 ? (
                    <EmptyState icon={GitFork}>
                        No block was replaced while this page was open
                    </EmptyState>
                ) : (
                    <div className="scrollbar-thin overflow-x-auto">
                        <table className="w-full text-[13px]">
                            <thead className="bg-muted/30 border-b">
                                <tr className="text-muted-foreground text-left text-[11px] tracking-wider uppercase">
                                    <th className="h-8 px-3 font-medium">Height</th>
                                    <th className="h-8 px-3 font-medium">Seen</th>
                                    <th className="h-8 px-3 font-medium">Set aside</th>
                                    <th className="h-8 px-3 font-medium">Adopted</th>
                                </tr>
                            </thead>
                            <tbody>
                                {forks.map((f) => (
                                    <tr
                                        key={`${f.blockNum}-${f.adopted.id}`}
                                        className="hover:bg-accent/40 border-b align-top last:border-b-0"
                                    >
                                        <td className="px-3 py-1.5">
                                            <Link
                                                to={`/blocks/${f.blockNum}`}
                                                className="text-primary font-mono font-medium tabular-nums hover:underline"
                                            >
                                                {formatNumber(f.blockNum)}
                                            </Link>
                                        </td>
                                        <td className="text-muted-foreground px-3 py-1.5">
                                            <TimeAgo time={f.seenAt} />
                                        </td>
                                        <td className="px-3 py-1.5">
                                            {f.abandoned.map((b) => (
                                                <BranchBlock key={b.id} {...b} />
                                            ))}
                                        </td>
                                        <td className="px-3 py-1.5">
                                            <BranchBlock {...f.adopted} />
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

const BranchBlock = ({
    id,
    producer,
    time,
}: {
    id: string;
    producer: string;
    time: string;
}) => (
    <div className="flex flex-wrap items-center gap-2">
        <Hash value={id} head={8} tail={6} />
        <AccountLink name={producer} />
        <span className="text-muted-foreground font-mono text-xs">
            {formatClock(time)}
        </span>
    </div>
);
