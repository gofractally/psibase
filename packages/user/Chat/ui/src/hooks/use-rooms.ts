// PUBLIC ROOMS, as the page's components reach them (../rooms.ts): the
// rooms the page was given, and one hook that keeps a read open for as
// long as what shows it is drawn.
import { useEffect, useRef, useState } from "react";

import { useChat } from "@/hooks/use-chat";
import type { Rooms } from "@/rooms";

/** The page's rooms; null: it was given none (the page a node serves), and nothing of a room is drawn. */
export const useRooms = (): Rooms | null => useChat().rooms;

/** The rooms, for a view that is drawn only where the page was given some (under `RoomsOnly`, ../pages/room.tsx). */
export const useGivenRooms = (): Rooms => {
    const rooms = useRooms();
    if (!rooms) throw new Error("a view of a room was drawn where the page has no rooms");
    return rooms;
};

/**
 * WHAT A READ SAYS NOW: `open` is opened when the component is drawn, told a new picture whenever the answer is
 * another, and closed when the component goes or `key` (which read, of what) is another. undefined: not told yet.
 * Nothing is read a second time, after an intent or otherwise.
 */
export const useLive = <T>(open: (tell: (now: T) => void) => () => void, key: string, kept = false): T | undefined => {
    const [shown, setShown] = useState<{ key: string; now: T }>();
    const latest = useRef(open);
    latest.current = open;
    useEffect(() => latest.current((now) => setShown({ key, now })), [key]);
    // (What was said of another read is void; `kept`: it stays drawn until this one is told, as what a search found
    // stays while the next letter's answer is on its way.)
    return shown && (kept || shown.key === key) ? shown.now : undefined;
};
