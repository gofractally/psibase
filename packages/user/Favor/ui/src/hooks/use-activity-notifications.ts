import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { useAssetMap } from "@/hooks/use-assets";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import { useActivityFeed } from "@/hooks/use-favor-data";
import { useInvalidateLedger } from "@/hooks/use-favor-mutations";
import {
    describeEvent,
    eventKey,
    isAlertEvent,
    isIncomingActivity,
    mergeForwarded,
} from "@/lib/activity";
import type { ActivityEvent } from "@/lib/graphql";
import { readSeen, rowsSince, writeSeen } from "@/lib/notifications";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { toast } from "@shared/shadcn/ui/sonner";

/**
 * What the bell shows, and the toasts for things that arrive while the app
 * is open. Mount it once, high up, so it runs on every page.
 *
 * "Unread" is rows that someone else did, newer than the last row the person
 * looked at. Opening the bell or the History page counts as looking.
 */
export function useActivityNotifications() {
    const { data: user } = useCurrentUser();
    const { data: raw, isSuccess } = useActivityFeed();
    const { byId, symbolOf, precisionOf } = useAssetMap();
    // A payment you forwarded is two rows. Show it once.
    const events = useMemo(
        () =>
            user
                ? mergeForwarded(
                      raw ?? [],
                      user,
                      (id) => byId.get(id)?.precision ?? 0,
                  )
                : (raw ?? []),
        [raw, user, byId],
    );
    const { label } = useFavorContacts("/accounts");
    const refreshLedger = useInvalidateLedger();

    const newestKey = events.length > 0 ? eventKey(events[0]) : "";

    // ---- unread count -----------------------------------------------------
    const [seen, setSeen] = useState<{ user: string; key: string | null } | null>(
        null,
    );
    useEffect(() => {
        setSeen(user ? { user, key: readSeen(user) } : null);
    }, [user]);

    const markSeen = useCallback(() => {
        if (!user || !isSuccess) return;
        writeSeen(user, newestKey);
        setSeen({ user, key: newestKey });
    }, [user, isSuccess, newestKey]);

    // First time on this device: start from now rather than flagging history.
    useEffect(() => {
        if (seen && seen.user === user && seen.key === null && isSuccess) {
            markSeen();
        }
    }, [seen, user, isSuccess, markSeen]);

    const unread = useMemo<ActivityEvent[]>(() => {
        if (!user || !seen || seen.user !== user || seen.key === null) {
            return [];
        }
        return rowsSince(events, eventKey, seen.key).filter((e) =>
            isIncomingActivity(e, user),
        );
    }, [events, seen, user]);

    // ---- toasts for rows that arrive while open ---------------------------
    const toasted = useRef<{ user: string; key: string } | null>(null);
    useEffect(() => {
        if (!user || !isSuccess) return;
        if (toasted.current?.user !== user) {
            toasted.current = { user, key: newestKey };
            return;
        }
        if (toasted.current.key === newestKey) return;
        const fresh = rowsSince(events, eventKey, toasted.current.key);
        toasted.current = { user, key: newestKey };
        if (fresh.length > 0) refreshLedger();
        for (const e of fresh.filter((e) => isIncomingActivity(e, user)).reverse()) {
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
        events,
        isSuccess,
        label,
        newestKey,
        precisionOf,
        refreshLedger,
        symbolOf,
        user,
    ]);

    return { user, events, unread, markSeen, symbolOf, precisionOf, label };
}
