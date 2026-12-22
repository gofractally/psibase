// WHAT THE PAGE SAYS, AND WHEN. Decisions only: nothing here touches a window, a frame or the network, so
// tests/ways.test.cjs runs them under node. js/data.js asks; js/app.js draws.
//
// Activity shows the person the log their supervisor keeps of what this browser sent as them (packages/user/
// Supervisor/ui/src/host/signed-rows.ts). A row's `state` is THE NETWORK'S WORD for what became of a transaction;
// nothing on this page is proven yet, and every label that repeats the network's word says so.
(function (root) {
    /**
     * What the page does where it is (as Teams' page: an app is used in Home).
     *   { go: true }             the tab goes to Home, with Activity open
     *   { ask: true, account }   Home carries: the supervisor is asked through Home's frame
     *   { sentence }             nothing is asked; the sentence is shown in place of the app
     */
    const where = (top, hello) => {
        if (top) return { go: true };
        if (!hello) return { sentence: "Activity opens inside Home." };
        if (!hello.account) return { sentence: "Sign in to Home to see what you sent." };
        if (hello.supervisor !== true) return { sentence: "Home does not pass this app's requests on this page." };
        return { ask: true, account: hello.account };
    };

    /**
     * Why the log was not read, as the page shows it. `code` is the supervisor's (common-lib `ClientPluginErrorCode`).
     *   leave: true    the person has not given this app leave: the page says where it is given, and offers to
     *                  have Home ask again (Home asks by itself only once, the first time the app is opened)
     */
    const refusal = (code, message) => {
        if (code === "no-leave") return { leave: true, sentence: "Activity has not been given leave to read what you sent.", more: "Switch it on in Home, under Settings, Apps. Or be asked again; Home asks at most once a minute." };
        if (code === "another-account") return { sentence: "Sign in to Home to see what you sent." };
        if (code === "unavailable" && /no call that reads the log/.test(String(message))) return { sentence: "Home does not pass the log to apps yet.", more: "The log is being kept in this browser all the same." };
        if (code === "unavailable") return { sentence: "The log could not be read just now.", detail: String(message || "") };
        return { sentence: "The log was not read.", detail: String(message || code || "") };
    };

    /** A whole number with thin separators: 4812345 -> "4,812,345". */
    const count = (n) => String(Math.trunc(Number(n) || 0)).replace(/\B(?=(\d{3})+(?!\d))/g, ",");

    /** After how long a transaction with no answer recorded stops reading "Sent" and reads "No answer" (ms). */
    const WAITED_MS = 2 * 60 * 1000;

    /**
     * A row's state in the page's words: `label`, a second line `note`, and `mark` (what is drawn beside the label:
     * "ok", "wait", "no", "alert" or ""). `now`: the time (ms).
     */
    const stateOf = (row, now) => {
        // The network named another transaction than the one that was sent: said before anything else.
        if (row.differs) return { key: "differs", label: "Another id", note: "the network named a different transaction", mark: "alert" };
        const answer = row.answer || {};
        switch (row.state) {
            case "final":
                return { key: "final", label: "Final", note: "the network's word", mark: "ok" };
            case "in-block":
                return { key: "in-block", label: "In a block", note: "the network's word", mark: "ok" };
            case "accepted":
                return { key: "accepted", label: "Accepted", note: "no block named", mark: "wait" };
            case "not-in":
                return { key: "not-in", label: "Not in", note: clip(answer.error || whyNot(answer), 60), mark: "no" };
            case "unknown":
                return { key: "unknown", label: "Not known", note: "the network stopped waiting", mark: "wait" };
            default:
                return now - row.at < WAITED_MS ? { key: "sent", label: "Sent", note: "waiting for an answer", mark: "wait" } : { key: "sent", label: "No answer", note: "none was recorded", mark: "wait" };
        }
    };
    const whyNot = (answer) => (answer.outcome === "expired" ? "expired" : answer.outcome === "failed" ? "failed in its block" : answer.outcome === "trial_failed" ? "refused" : answer.status ? `the network answered ${answer.status}` : "refused");
    const clip = (text, most) => {
        const t = String(text || "").replace(/\s+/g, " ").trim();
        return t.length > most ? `${t.slice(0, most - 1)}…` : t;
    };

    /** What a row is of: the first action as `service · method`, and how many more there were. */
    const titleOf = (row) => {
        const first = row.actions && row.actions[0];
        if (!first) return { title: "Not a transaction", more: "" };
        const rest = (row.actionCount || row.actions.length) - 1;
        return { title: `${first.service} · ${first.method}`, more: rest > 0 ? `+${rest} more` : "" };
    };

    /** The line under a row's title: the block the network named, and the app whose page sent it where that is another than the first action's. */
    const underOf = (row) => {
        const block = row.answer && row.answer.block ? `block ${count(row.answer.block.number)}` : "no block";
        const first = row.actions && row.actions[0];
        const via = row.app && (!first || row.app !== first.service) ? ` · from ${row.app}` : "";
        const role = row.as ? ` · as ${row.as}` : "";
        const unasked = row.background ? " · in the background" : "";
        return `${block}${via}${role}${unasked}`;
    };

    /**
     * A TRANSACTION NO PAGE ASKED FOR (an app's plugin sent it of its own accord, by the person's switch "Background
     * transactions"): what the page says of it, with the app's own words for it where it gave any. "": a page asked.
     */
    const backgroundOf = (row) => (!row.background ? "" : row.words ? `no page asked for it · the app says: ${row.words}` : "no page asked for it");

    /** Whose page sent it, in words: the app, and where that app was shown when it was not at its own address. */
    const pageOf = (row) => {
        if (!row.app) return "not recorded";
        if (!row.shell || row.shell === row.app) return row.app;
        return `${row.app}, shown in ${row.shell === "home" ? "Home" : row.shell === "cli" ? "the terminal" : row.shell}`;
    };

    const two = (n) => String(n).padStart(2, "0");
    /** A time for a row: today "14:02", this year "3 Dec 14:02", else "3 Dec 2026". `now`, `at`: ms. */
    const timeOf = (at, now) => {
        const d = new Date(at);
        const n = new Date(now);
        const clock = `${two(d.getHours())}:${two(d.getMinutes())}`;
        if (d.toDateString() === n.toDateString()) return clock;
        const day = `${d.getDate()} ${MONTHS[d.getMonth()]}`;
        return d.getFullYear() === n.getFullYear() ? `${day} ${clock}` : `${day} ${d.getFullYear()}`;
    };
    const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

    /** The four figures over the list, counted from the rows that are loaded. */
    const tally = (rows, now) => {
        const t = { sent: rows.length, in: 0, notIn: 0, open: 0 };
        for (const row of rows) {
            const key = stateOf(row, now).key;
            if (key === "in-block" || key === "final") ++t.in;
            else if (key === "not-in") ++t.notIn;
            else ++t.open;
        }
        return t;
    };

    /**
     * The rows shown, with an earlier reading added. The reading starts AT the last row's millisecond (two rows
     * can share one), so it may repeat rows that are shown: a row is itself by its time and its name.
     */
    const earlier = (shown, read) => {
        const have = new Set(shown.map((r) => `${r.at}/${r.name}`));
        return shown.concat(read.filter((r) => !have.has(`${r.at}/${r.name}`)));
    };

    /** What it was signed with, in words: the block it named and until when it could go in. */
    const signedWith = (row) => {
        const t = row.tapos;
        if (!t) return [];
        // (A sequenced transaction carries its sequence where the expiration is: common-lib tapos.ts `SEQUENCED_FLAG`.)
        const sequenced = (t.flags & 2) !== 0;
        return [
            ["Names block", `slot ${t.refBlockIndex}, ending ${(t.refBlockSuffix >>> 0).toString(16).padStart(8, "0")}`],
            sequenced ? ["Sequence", count(t.expiration)] : ["Good until", new Date(t.expiration * 1000).toISOString().replace(".000Z", "Z")],
        ];
    };

    /** What each "i" says: one sentence, and the part of "How this works" it links to. */
    const TIPS = {
        head: { text: "Each transaction is written here before it leaves this browser.", to: "how-kept" },
        in: { text: "The network said these are in a block. That is its word: nothing here is proven yet.", to: "how-word" },
        notIn: { text: "The network said these were refused, failed or expired. That is its word too.", to: "how-word" },
        open: { text: "No block was named: still waiting, or no answer was recorded.", to: "how-open" },
        list: { text: "This browser only. Another browser or phone keeps a list of its own.", to: "how-device" },
    };

    /**
     * A PRESS ON A LINK OF THE PAGE: the place of this page it leads to, which the page then goes to ITSELF (it writes
     * the address and draws), or nothing, which leaves the press to the browser. The page goes itself for a plain
     * press on a link to `#/...`. Followed as a link, that is a move inside the same document, and in WebKit the
     * frame around the page fires `load` for such a move, which Home reads as the page having left for another,
     * and covers it (gofractally/psibase#2723; seen in Playwright's WebKit 27.2, and Chromium fires none).
     * `history.pushState` to the same address fires none in either. A press with a key held, or with another
     * button, is the browser's own (a new tab). `same`: the address is that place already, so nothing is written.
     */
    const placeOf = (press, href, hash) => {
        if (!press || press.defaultPrevented || press.button !== 0 || press.metaKey || press.ctrlKey || press.shiftKey || press.altKey) return undefined;
        if (typeof href !== "string" || !href.startsWith("#/")) return undefined;
        return { to: href, same: href === hash };
    };

    /** What the page says while Home has its question up. */
    const ASKING = { sentence: "Home is asking you.", more: "Activity reads nothing until you answer." };

    const ways = { where, refusal, count, stateOf, titleOf, underOf, backgroundOf, pageOf, timeOf, tally, earlier, signedWith, clip, placeOf, TIPS, ASKING, WAITED_MS };
    if (typeof module === "object" && module.exports) module.exports = ways;
    else root.ActivityWays = ways;
})(typeof window === "undefined" ? globalThis : window);
