// THE LOG PAGE'S LEVEL CHOICE. The node's log is quiet at `info`: an idle
// node writes one "Chain activity" summary a minute, and the page looks dead
// unless it says so. The page offers `info` and `debug`, and the choice is
// this connection's alone: the log's socket (`/native/admin/log`) takes a
// logger configuration from each client, `{"filter": <text>}`, in the filter
// language of a logger in the node's config (`filter = Severity >= info`).
// Nothing of the node's own loggers is changed by it.
//
// This file imports nothing, so that its test reads it as it is
// (test/log-level.test.mjs).

export const LEVELS = ["info", "debug"] as const;
export type Level = (typeof LEVELS)[number];

/** The filter for a level and everything above it. */
export const levelFilter = (level: Level): string => `Severity >= ${level}`;

/** What is sent on the socket to set this connection's filter. */
export const filterMessage = (filter: string): string => JSON.stringify({ filter });

/** The level a filter is, where it is exactly one of the two; nothing for a filter written by hand. */
export const levelOf = (filter: string): Level | undefined => {
    const written = filter.trim().replace(/\s+/g, " ");
    return LEVELS.find((level) => levelFilter(level) === written);
};

/** The one line that says what the page is showing. */
export const filterNote = (filter: string): string => {
    const level = levelOf(filter);
    if (level === "info") return "Showing info and above; an idle node writes one summary a minute";
    if (level) return `Showing ${level} and above`;
    // (The node sends nothing on this socket before it has a configuration.)
    return filter.trim() ? `Showing what this filter lets through: ${filter.trim()}` : "No filter is set: the node sends nothing until one is";
};
