import { useEffect, useMemo, useState } from "react";
import { Link, useLocation } from "react-router-dom";

import { Bell, TriangleAlert } from "lucide-react";

import { useActivityNotifications } from "@/hooks/use-activity-notifications";
import { describeEvent, eventKey, formatWhen, isAlertEvent } from "@/lib/activity";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import {
    Popover,
    PopoverContent,
    PopoverTrigger,
} from "@shared/shadcn/ui/popover";

const PREVIEW = 5;

/**
 * A bell for the top bar. The badge counts what other people did since the
 * last time you looked. Opening it shows the latest few rows and a way to the
 * full history. Opening it, or visiting History, counts as looking.
 */
export function NotificationBell() {
    const { pathname } = useLocation();
    const { user, events, unread, markSeen, symbolOf, precisionOf, label } =
        useActivityNotifications();
    const [open, setOpen] = useState(false);
    // What was new when the bell opened, so those rows stay marked while it
    // is open even though the badge has already cleared.
    const [fresh, setFresh] = useState<Set<string>>(new Set());

    useEffect(() => {
        if (pathname === "/history") markSeen();
    }, [pathname, markSeen]);

    const unreadKeys = useMemo(() => new Set(unread.map(eventKey)), [unread]);
    const rows = events.slice(0, PREVIEW);

    if (!user) return null;

    const count = unread.length;
    const hasAlert = unread.some(isAlertEvent);

    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                setOpen(next);
                if (next) {
                    setFresh(unreadKeys);
                    markSeen();
                }
            }}
        >
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="relative"
                    aria-label={
                        count > 0
                            ? `Notifications, ${count} new`
                            : "Notifications"
                    }
                >
                    <Bell className="size-5" />
                    {count > 0 ? (
                        <span
                            className={cn(
                                "absolute -top-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[10px] leading-none font-semibold text-white",
                                hasAlert ? "bg-destructive" : "bg-red-500",
                            )}
                        >
                            {count > 9 ? "9+" : count}
                        </span>
                    ) : null}
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-[22rem] max-w-[calc(100vw-1.5rem)] p-0">
                <div className="border-b px-4 py-3 text-sm font-medium">
                    Activity
                </div>
                {rows.length === 0 ? (
                    <p className="text-muted-foreground px-4 py-6 text-center text-sm">
                        Nothing yet.
                    </p>
                ) : (
                    <ul className="max-h-[60dvh] divide-y overflow-y-auto">
                        {rows.map((e, i) => {
                            const { title, detail } = describeEvent(
                                e,
                                user,
                                symbolOf,
                                precisionOf,
                                label,
                            );
                            const key = eventKey(e);
                            const isNew = fresh.has(key);
                            const alert = isAlertEvent(e);
                            return (
                                <li
                                    key={`${key}-${i}`}
                                    className={cn(
                                        "flex gap-2 px-4 py-3",
                                        alert &&
                                            "border-l-destructive bg-destructive/5 border-l-4 pl-3",
                                    )}
                                >
                                    <span
                                        aria-hidden
                                        className={cn(
                                            "mt-1.5 size-2 shrink-0 rounded-full",
                                            isNew ? "bg-red-500" : "bg-transparent",
                                        )}
                                    />
                                    <div className="min-w-0 space-y-0.5">
                                        <p
                                            className={cn(
                                                "flex items-start gap-1.5 text-sm leading-snug font-medium",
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
                                        {detail ? (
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
                                        ) : null}
                                        <p className="text-muted-foreground text-xs tabular-nums">
                                            {formatWhen(e.blockTime) || "—"}
                                        </p>
                                    </div>
                                </li>
                            );
                        })}
                    </ul>
                )}
                <div className="border-t px-2 py-2">
                    <Button
                        asChild
                        variant="ghost"
                        size="sm"
                        className="w-full"
                        onClick={() => setOpen(false)}
                    >
                        <Link to="/history">See all activity</Link>
                    </Button>
                </div>
            </PopoverContent>
        </Popover>
    );
}
