// THE LOG SOCKET'S FILTER IS THE PAGE'S, WHENEVER THE SOCKET OPENS. The node
// sends nothing on the log's socket until it has been sent a filter
// (src/log/level.ts), so the page always sends one: the filter it has AT
// THE MOMENT THE SOCKET OPENS, and again each time the filter changes.
//
// The moment matters where the node is far away: the socket takes its time
// to open, and a level pressed meanwhile is the page's filter by then. (It
// was lost: a change was sent only to a socket that was already open, and a
// socket that opened was sent the filter the page had when the socket was
// MADE.) The same holds for a socket made again after the connection was
// lost: it is sent the latest.
//
// This file imports only level.ts and nothing of the page, so that its
// test reads it as it is (test/log-filter-socket.test.mjs).
import { filterMessage } from "./level.ts";

interface SocketLike {
    readyState: number;
    send: (data: string) => void;
    addEventListener: (type: "open", listener: () => void) => void;
}

const OPEN = 1;

export const filterSocket = (initial: string) => {
    let filter = initial;
    let socket: SocketLike | undefined;
    const send = (to: SocketLike) => {
        // (An empty filter is not one: the node then sends nothing, which the page says.)
        if (!filter.trim() || to !== socket || to.readyState !== OPEN) return false;
        to.send(filterMessage(filter));
        return true;
    };
    return {
        /** The page's filter changed. True if it was sent now; otherwise it is sent when the socket opens. */
        set: (next: string): boolean => {
            filter = next;
            return socket !== undefined && send(socket);
        },
        /** The socket the page now has: when it opens it is sent the filter the page has then. */
        attach: (next: SocketLike) => {
            socket = next;
            next.addEventListener("open", () => void send(next));
        },
        /** The filter as the page has it. */
        current: () => filter,
    };
};
