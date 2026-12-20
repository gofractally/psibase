// WHAT A ROW SAYS OF A TIME, AND WHAT STANDS WHERE A ROW CANNOT BE DRAWN. Decisions only: nothing here touches a
// window or a document, so tests/rows.test.cjs runs them under node. js/app.js draws with them.
//
// A TIME IS ITS WRITER'S WORD. The time on a message is the one its writer's own device wrote down, a number of
// milliseconds, and nothing on the way here checks it. A number can be no date at all: a calendar ends 8.64e15
// milliseconds either side of 1970, and the browser's own formatter THROWS past that. So every text of a time is
// made here, by a function that answers a string for anything it is handed: the words where the time is a date,
// and "" where it is not. Never a throw, and never the formatter's "Invalid Date" or a "NaN".
(function (root) {
    /** How far a date goes, either side of 1970 (the language's own limit). */
    const FURTHEST = 8.64e15;
    /**
     * The time as a date's number, or null where it is none. A date is a NUMBER within the limit: the plugin hands
     * a time as a number wherever it is one a calendar holds, and as text only for a number too large to be one.
     */
    const when = (value) => (typeof value === "number" && Math.abs(value) <= FURTHEST ? value : null);

    const clockOf = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
    const dayOf = new Intl.DateTimeFormat(undefined, { weekday: "long", month: "long", day: "numeric" });
    const startOfDay = (ms) => new Date(new Date(ms).setHours(0, 0, 0, 0)).getTime();

    /** The time of day beside a message. "": its time is no date. */
    const clock = (value) => {
        const ms = when(value);
        return ms === null ? "" : clockOf.format(ms);
    };
    /**
     * The day a line is under, as a number that is the same for every time of that day here. null: its time is no
     * date, and it has no day of its own (it stays under the day line before it).
     */
    const day = (value) => {
        const ms = when(value);
        return ms === null ? null : startOfDay(ms);
    };
    /** The words of a day line: Today, Yesterday, or the date. "": the time is no date. */
    const dayLabel = (value) => {
        const ms = when(value);
        if (ms === null) return "";
        const days = Math.round((startOfDay(Date.now()) - startOfDay(ms)) / 86_400_000);
        return days === 0 ? "Today" : days === 1 ? "Yesterday" : dayOf.format(ms);
    };
    /**
     * How long ago, in words, after `lead` ("Last reply ", say). "": the time is no date, and then the lead is
     * not said either.
     */
    const ago = (value, lead) => {
        const ms = when(value);
        if (ms === null) return "";
        const minutes = Math.max(1, Math.round((Date.now() - ms) / 60_000));
        const hours = Math.round(minutes / 60);
        const days = Math.round(hours / 24);
        const words = minutes < 60 ? `${minutes} min ago` : hours < 24 ? `${hours} ${hours === 1 ? "hour" : "hours"} ago` : `${days} ${days === 1 ? "day" : "days"} ago`;
        return `${lead || ""}${words}`;
    };
    /** Whether `after` was written within five minutes of `before`. Never, where either time is no date. */
    const soon = (before, after) => {
        const [first, second] = [when(before), when(after)];
        return first !== null && second !== null && second - first < 5 * 60_000;
    };

    // ONE ROW NEVER TAKES THE REST DOWN. The page builds every pane before it shows any, so one row that could not
    // be drawn (whatever the reason: this is not a check of what a member wrote, it is a wall around a row) used
    // to leave nothing on screen at all. Each row is drawn through `row`: one that cannot be drawn is a plain row
    // that says so, and everything around it is drawn as ever.
    /**
     * The row `draw` makes. Where it cannot be made (`draw` throws): the row `instead` makes, after `tell` was
     * told what the machinery said. That goes where the page keeps what lies behind a refusal, never into the row.
     */
    const row = (draw, instead, tell) => {
        try {
            return draw();
        } catch (error) {
            tell(error);
            return instead();
        }
    };
    /** What stands in place of a row that cannot be drawn, by what the row is. */
    const UNSHOWN = {
        message: "This message cannot be shown.",
        thread: "This thread cannot be shown.",
        draft: "This draft cannot be shown.",
        channel: "This channel cannot be shown.",
        person: "This person cannot be shown.",
        team: "This team cannot be shown.",
    };

    const rows = { when, clock, day, dayLabel, ago, soon, row, UNSHOWN, FURTHEST };
    if (typeof module === "object" && module.exports) module.exports = rows;
    else root.TeamsRows = rows;
})(typeof window === "undefined" ? globalThis : window);
