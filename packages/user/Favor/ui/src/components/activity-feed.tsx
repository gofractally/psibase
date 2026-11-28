import { useEffect, useMemo, useRef, useState } from "react";

import { TriangleAlert } from "lucide-react";

import { useAssetMap } from "@/hooks/use-assets";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import { useActivityFeed, useActivityWith } from "@/hooks/use-favor-data";
import { useInvalidateLedger } from "@/hooks/use-favor-mutations";
import { isNamedAccount } from "@/lib/contacts";
import {
    activityMatches,
    describeEvent,
    eventKey,
    eventTouchesAsset,
    formatWhen,
    isAlertEvent,
    isIncomingActivity,
    kindLabel,
    type ActivityFilter,
} from "@/lib/activity";
import { displayAmount } from "@/lib/amount";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { cn } from "@shared/lib/utils";
import { Badge } from "@shared/shadcn/ui/badge";
import { Button } from "@shared/shadcn/ui/button";
import { toast } from "@shared/shadcn/ui/sonner";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@shared/shadcn/ui/table";

const FILTERS: { id: ActivityFilter; label: string }[] = [
    { id: "all", label: "All" },
    { id: "payments", label: "Payments" },
    { id: "claims", label: "Claims" },
    { id: "books", label: "Books" },
    { id: "requests", label: "Requests" },
    { id: "lines", label: "Lines" },
];

/** The sentence for a row. An alert row gets an icon and red text. */
function EventTitle({ title, alert }: { title: string; alert: boolean }) {
    return (
        <p
            className={cn(
                "flex items-start gap-1.5 text-sm font-medium leading-snug",
                alert && "text-destructive",
            )}
        >
            {alert ? (
                <TriangleAlert
                    aria-hidden
                    className="mt-0.5 size-3.5 shrink-0"
                />
            ) : null}
            <span>{title}</span>
        </p>
    );
}

function KindBadge({
    kind,
    alert,
    incoming,
    className,
}: {
    kind: string;
    alert: boolean;
    incoming: boolean;
    className?: string;
}) {
    return (
        <Badge
            variant={alert ? "destructive" : incoming ? "secondary" : "outline"}
            className={cn("whitespace-nowrap", className)}
        >
            {kindLabel(kind)}
        </Badge>
    );
}

export function ActivityFeed({
    counterparty,
    assetId,
    limit,
    showFilters = true,
}: {
    counterparty?: string;
    /** When set, only events in this currency (including FX that touches it). */
    assetId?: number;
    /** Show only the newest N rows. */
    limit?: number;
    showFilters?: boolean;
} = {}) {
    const { data: user } = useCurrentUser();
    const { symbolOf, precisionOf } = useAssetMap();
    const { label } = useFavorContacts("/accounts");
    const feed = useActivityFeed();
    const withParty = useActivityWith(counterparty);
    const { data: events = [], isLoading, isError } = counterparty
        ? withParty
        : feed;
    const [filter, setFilter] = useState<ActivityFilter>("all");
    const refreshLedger = useInvalidateLedger();
    const seenKey = useRef<string | null>(null);
    const seenFor = useRef<string | null>(null);

    const rows = useMemo(
        () =>
            events.filter(
                (e) =>
                    activityMatches(e.kind, filter) &&
                    (assetId === undefined || eventTouchesAsset(e, assetId)),
            ),
        [events, filter, assetId],
    );
    const shown = useMemo(
        () => (limit === undefined ? rows : rows.slice(0, limit)),
        [rows, limit],
    );
    const currencyEmpty =
        assetId !== undefined &&
        events.length > 0 &&
        !events.some((e) => eventTouchesAsset(e, assetId));

    useEffect(() => {
        if (!user || events.length === 0) return;
        const scope = counterparty ?? "";
        const newest = eventKey(events[0]);
        if (seenFor.current !== scope || seenKey.current === null) {
            seenFor.current = scope;
            seenKey.current = newest;
            return;
        }
        if (newest === seenKey.current) return;
        const incoming: typeof events = [];
        let anyNew = false;
        for (const e of events) {
            if (eventKey(e) === seenKey.current) break;
            anyNew = true;
            if (!counterparty && isIncomingActivity(e, user)) incoming.push(e);
        }
        seenKey.current = newest;
        if (anyNew) refreshLedger();
        for (const e of incoming.reverse()) {
            const { title, detail } = describeEvent(
                e,
                user,
                symbolOf,
                precisionOf,
                label,
            );
            if (isAlertEvent(e)) {
                // Someone cut your claim without you. Stay on screen longer.
                toast.warning(title, { description: detail, duration: 15000 });
            } else {
                toast(title);
            }
        }
    }, [
        counterparty,
        events,
        user,
        symbolOf,
        precisionOf,
        label,
        refreshLedger,
    ]);

    return (
        <div>
            {showFilters ? (
                <div className="mb-4 flex flex-wrap gap-2">
                    {FILTERS.map((f) => (
                        <Button
                            key={f.id}
                            type="button"
                            size="sm"
                            variant={filter === f.id ? "default" : "outline"}
                            onClick={() => setFilter(f.id)}
                        >
                            {f.label}
                        </Button>
                    ))}
                </div>
            ) : null}
            {isLoading ? (
                <p className="text-muted-foreground text-sm">Loading history…</p>
            ) : isError ? (
                <p className="text-destructive text-sm">
                    Could not load history. Reinstall Favor if event indexes are
                    missing (call init again).
                </p>
            ) : rows.length === 0 ? (
                <p className="text-muted-foreground text-sm">
                    {events.length === 0
                        ? counterparty
                            ? "No activity with this account yet."
                            : "No activity yet. Path pays, invoices, booked expenses, and claim transfers show up here."
                        : currencyEmpty
                          ? "Nothing in this currency yet."
                          : "Nothing in this filter."}
                </p>
            ) : (
                <>
                    <ul className="space-y-2 sm:hidden">
                        {shown.map((e, i) => {
                            const { title, detail } = describeEvent(
                                e,
                                user ?? "",
                                symbolOf,
                                precisionOf,
                                label,
                            );
                            const incoming = isIncomingActivity(
                                e,
                                user ?? "",
                            );
                            const alert = isAlertEvent(e);
                            const amountAssetId =
                                e.kind === "path_pay"
                                    ? e.otherAssetId
                                    : e.assetId;
                            const amountValue =
                                e.kind === "path_pay" ? e.netted : e.amount;
                            return (
                                <li
                                    key={`${eventKey(e)}-${i}`}
                                    className={cn(
                                        "rounded-lg border px-3 py-3",
                                        alert &&
                                            "border-destructive/60 bg-destructive/5",
                                    )}
                                >
                                    <div className="flex items-start justify-between gap-2">
                                        <EventTitle
                                            title={title}
                                            alert={alert}
                                        />
                                        <KindBadge
                                            kind={e.kind}
                                            alert={alert}
                                            incoming={incoming}
                                            className="shrink-0"
                                        />
                                    </div>
                                    {detail ? (
                                        <p
                                            className={cn(
                                                "mt-1 text-xs",
                                                alert
                                                    ? "text-destructive/80"
                                                    : "text-muted-foreground",
                                            )}
                                        >
                                            {detail}
                                        </p>
                                    ) : null}
                                    <div className="mt-2 flex items-baseline justify-between gap-2">
                                        <span className="truncate text-sm font-medium">
                                            {!isNamedAccount(e.counterparty)
                                                ? "Anyone"
                                                : label(e.counterparty)}
                                        </span>
                                        <span className="font-mono text-sm whitespace-nowrap tabular-nums">
                                            {displayAmount(amountValue)}{" "}
                                            {symbolOf(amountAssetId)}
                                        </span>
                                    </div>
                                    <p className="text-muted-foreground mt-1 text-xs tabular-nums">
                                        {formatWhen(e.blockTime) || "—"}
                                    </p>
                                </li>
                            );
                        })}
                    </ul>
                    <div className="hidden overflow-x-auto rounded-md border sm:block">
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead className="whitespace-nowrap">
                                        When
                                    </TableHead>
                                    <TableHead>What</TableHead>
                                    <TableHead>With</TableHead>
                                    <TableHead className="text-right">
                                        Amount
                                    </TableHead>
                                    <TableHead>Kind</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {shown.map((e, i) => {
                                    const { title, detail } = describeEvent(
                                        e,
                                        user ?? "",
                                        symbolOf,
                                        precisionOf,
                                        label,
                                    );
                                    const incoming = isIncomingActivity(
                                        e,
                                        user ?? "",
                                    );
                                    const alert = isAlertEvent(e);
                                    const amountAssetId =
                                        e.kind === "path_pay"
                                            ? e.otherAssetId
                                            : e.assetId;
                                    const amountValue =
                                        e.kind === "path_pay"
                                            ? e.netted
                                            : e.amount;
                                    return (
                                        <TableRow
                                            key={`${eventKey(e)}-${i}`}
                                            className={cn(
                                                alert &&
                                                    "bg-destructive/5 hover:bg-destructive/10",
                                            )}
                                        >
                                            <TableCell
                                                className={cn(
                                                    "text-muted-foreground whitespace-nowrap text-xs tabular-nums",
                                                    alert &&
                                                        "border-l-destructive border-l-4",
                                                )}
                                            >
                                                {formatWhen(e.blockTime) ||
                                                    "—"}
                                            </TableCell>
                                            <TableCell className="min-w-[16rem]">
                                                <EventTitle
                                                    title={title}
                                                    alert={alert}
                                                />
                                                <p
                                                    className={cn(
                                                        "text-xs",
                                                        alert
                                                            ? "text-destructive/80"
                                                            : "text-muted-foreground",
                                                    )}
                                                >
                                                    {detail}
                                                </p>
                                            </TableCell>
                                            <TableCell className="font-medium">
                                                {!isNamedAccount(
                                                    e.counterparty,
                                                )
                                                    ? "Anyone"
                                                    : label(e.counterparty)}
                                            </TableCell>
                                            <TableCell className="text-right font-mono text-sm whitespace-nowrap">
                                                {displayAmount(amountValue)}{" "}
                                                {symbolOf(amountAssetId)}
                                            </TableCell>
                                            <TableCell>
                                                <KindBadge
                                                    kind={e.kind}
                                                    alert={alert}
                                                    incoming={incoming}
                                                />
                                            </TableCell>
                                        </TableRow>
                                    );
                                })}
                            </TableBody>
                        </Table>
                    </div>
                </>
            )}
        </div>
    );
}
