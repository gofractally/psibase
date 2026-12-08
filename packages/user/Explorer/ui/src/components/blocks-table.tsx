import { useRef } from "react";
import { Link } from "react-router-dom";

import type { BlockRecord } from "@/lib/types";
import { formatBytes, formatClock, formatNumber } from "@/lib/format";
import { hasEventRoot } from "@/store/live-chain";

import { AccountLink } from "@/components/account-link";
import { EmptyState } from "@/components/empty-state";
import { Hash } from "@/components/hash";
import { TimeAgo } from "@/components/time-ago";

import { cn } from "@shared/lib/utils";

interface Props {
    blocks: BlockRecord[];
    compact?: boolean;
    animateNew?: boolean;
    emptyMessage?: string;
    className?: string;
}

const Th = ({
    children,
    className,
}: {
    children?: React.ReactNode;
    className?: string;
}) => (
    <th
        className={cn(
            "text-muted-foreground h-8 px-3 text-left text-[11px] font-medium tracking-wider uppercase whitespace-nowrap",
            className,
        )}
    >
        {children}
    </th>
);

const Td = ({
    children,
    className,
}: {
    children?: React.ReactNode;
    className?: string;
}) => (
    <td className={cn("px-3 py-1.5 align-middle whitespace-nowrap", className)}>
        {children}
    </td>
);

export const BlocksTable = ({
    blocks,
    compact = false,
    animateNew = true,
    emptyMessage = "No blocks",
    className,
}: Props) => {
    const initialMax = useRef<number | null>(null);
    if (initialMax.current === null && blocks.length > 0) {
        initialMax.current = Math.max(...blocks.map((b) => b.header.blockNum));
    }

    return (
        <div
            className={cn(
                "scrollbar-thin overflow-x-auto",
                blocks.length === 0 && "flex flex-1 flex-col",
                className,
            )}
        >
            <table className="w-full text-[13px]">
                <thead className="bg-muted/30 border-b">
                    <tr>
                        <Th>Height</Th>
                        <Th>Age</Th>
                        {!compact && <Th>Time</Th>}
                        <Th>Provider</Th>
                        <Th>Block ID</Th>
                        <Th className="text-right">Size</Th>
                        <Th className="text-center">Merkle events</Th>
                        {!compact && (
                            <>
                                <Th className="text-right">Term</Th>
                                <Th className="text-right">Commit</Th>
                            </>
                        )}
                    </tr>
                </thead>
                <tbody>
                    {blocks.map((b) => {
                        const events = hasEventRoot(b.header);
                        const lag = b.header.blockNum - b.header.commitNum;
                        const isNew =
                            animateNew &&
                            initialMax.current !== null &&
                            b.header.blockNum > initialMax.current;
                        return (
                            <tr
                                key={b.id}
                                className={cn(
                                    "hover:bg-accent/40 border-b transition-colors last:border-b-0",
                                    isNew && "row-enter",
                                )}
                            >
                                <Td>
                                    <Link
                                        to={`/blocks/${b.header.blockNum}`}
                                        className="text-primary font-mono font-medium tabular-nums hover:underline"
                                    >
                                        {formatNumber(b.header.blockNum)}
                                    </Link>
                                </Td>
                                <Td className="text-muted-foreground">
                                    <TimeAgo time={b.header.time} />
                                </Td>
                                {!compact && (
                                    <Td className="text-muted-foreground font-mono text-xs">
                                        {formatClock(b.header.time)}
                                    </Td>
                                )}
                                <Td>
                                    <AccountLink name={b.header.producer} />
                                </Td>
                                <Td>
                                    <Hash
                                        value={b.id}
                                        to={`/blocks/${b.header.blockNum}`}
                                        head={8}
                                        tail={6}
                                    />
                                </Td>
                                <Td className="text-right tabular-nums">
                                    {formatBytes(b.size)}
                                </Td>
                                <Td className="text-center">
                                    {events ? (
                                        <Link
                                            to={`/blocks/${b.header.blockNum}`}
                                            className="text-primary hover:underline"
                                            title="This block's header has an event root"
                                        >
                                            yes
                                        </Link>
                                    ) : (
                                        <span className="text-muted-foreground/60">—</span>
                                    )}
                                </Td>
                                {!compact && (
                                    <>
                                        <Td className="text-muted-foreground text-right tabular-nums">
                                            {b.header.term}
                                        </Td>
                                        <Td className="text-right tabular-nums">
                                            {lag === 0 ? (
                                                <span className="text-emerald-500">
                                                    ✓
                                                </span>
                                            ) : (
                                                <span className="text-amber-500">
                                                    −{lag}
                                                </span>
                                            )}
                                        </Td>
                                    </>
                                )}
                            </tr>
                        );
                    })}
                </tbody>
            </table>
            {blocks.length === 0 && <EmptyState>{emptyMessage}</EmptyState>}
        </div>
    );
};
