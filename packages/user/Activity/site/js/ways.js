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

    /**
     * JSON TEXT, SET OUT OVER LINES, WITH NOTHING IN IT READ AS A NUMBER: a number of twenty digits leaves as the
     * digits it came with (`JSON.parse` would round it). Text that is not JSON's is given back as it is.
     */
    const setOut = (json) => {
        const text = String(json);
        let out = "";
        let depth = 0;
        const line = () => `\n${"  ".repeat(depth)}`;
        for (let i = 0; i < text.length; ++i) {
            const c = text[i];
            if (c === '"') {
                let j = i + 1;
                while (j < text.length && text[j] !== '"') j += text[j] === "\\" ? 2 : 1;
                if (j >= text.length) return text;
                out += text.slice(i, j + 1);
                i = j;
            } else if (c === "{" || c === "[") {
                let j = i + 1;
                while (j < text.length && /\s/.test(text[j])) ++j;
                if (text[j] === (c === "{" ? "}" : "]")) {
                    out += c + text[j];
                    i = j;
                } else {
                    ++depth;
                    out += c + line();
                }
            } else if (c === "}" || c === "]") {
                if (depth === 0) return text;
                --depth;
                out += line() + c;
            } else if (c === ",") out += c + line();
            else if (c === ":") out += ": ";
            else if (!/\s/.test(c)) out += c;
        }
        return depth === 0 ? out : text;
    };

    /**
     * WHAT THE PAGE SHOWS OF ONE ACTION'S ARGUMENTS (issues 3064, 3069). `action`: as the supervisor hands it on the
     * one row asked for: `data`, its arguments' bytes as hex, where the log kept them; or `pruned`, `{ size, hash }`,
     * where it kept only how many bytes they were and their SHA-256 (a large argument of a transaction too large
     * to be kept whole); neither on a row from before either was kept. `reading`: what the shared reader said of
     * `data` against the schema the service publishes NOW:
     *   { read: true, json }    the arguments as JSON text
     *   { read: false, why }    not read, and why (no schema published, no such action in it, the bytes do not fit)
     *   undefined               not asked yet
     * Answers `{ json, note }`, or `{ hex, why }` (the bytes as they are, with the reason), or `{ why, hash? }` (no
     * bytes). Never a JSON that was not read from the bytes.
     */
    const argumentsOf = (row, action, reading) => {
        const data = action && action.data;
        if (typeof data !== "string") {
            const pruned = action && action.pruned;
            if (pruned && typeof pruned.hash === "string" && pruned.hash) return { why: `The large part was not kept on this device: ${count(pruned.size)} bytes. Their SHA-256:`, hash: pruned.hash };
            return row.unread ? { why: "Not shown: the bytes could not be read." } : { why: "Not shown: the bytes were not kept on this device." };
        }
        if (!reading) return { hex: data, why: "The service's schema is being read." };
        if (reading.read !== true) return { hex: data, why: String(reading.why || "The arguments were not read.") };
        return { json: setOut(reading.json), note: "as the service's schema reads them today" };
    };

    /** What a row's own screen says of how much of the transaction this device holds; "": all of it, or a row from before this was said. */
    const keptOf = (row) => (row.pruned === true ? "the pruned form: large arguments as their size and hash" : "");

    /** Digits (a whole number, "-" before a negative one) as a BigInt; undefined: not digits. */
    const whole = (digits) => (typeof digits === "string" && /^-?\d+$/.test(digits) ? BigInt(digits) : typeof digits === "number" && Number.isSafeInteger(digits) ? BigInt(digits) : undefined);
    const grouped = (n) => (n < 0n ? "-" : "") + String(n < 0n ? -n : n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    /** A time in nanoseconds as milliseconds with three places: 1234567 -> "1.235 ms". Below a microsecond: "812 ns". */
    const ranFor = (ns) => {
        if (ns < 1000n) return `${ns} ns`;
        const micro = (ns + 500n) / 1000n;
        return `${grouped(micro / 1000n)}.${String(micro % 1000n).padStart(3, "0")} ms`;
    };
    const bytesOf = (n) => `${grouped(n)} ${n === 1n ? "byte" : "bytes"}`;

    /**
     * WHAT THE PAGE SAYS OF WHAT A TRANSACTION WAS BILLED (issue 3064). The network tells the payer's device once,
     * as the block is made, and names no transaction; the supervisor files it on a row ONLY where it is certain
     * whose it is: one bill heard for the payer in that block, and one transaction of the payer's from this browser
     * in it.
     *   row.billed      whole numbers as digits: cpuNs, netBytes, diskAdded, diskRemoved, cost
     *   row.billShared  { bills, sent }: the block held that many bills and transactions; nothing is told apart
     * Answers null (the network named no block: there is no bill to speak of), `{ lines }` or `{ sentence }`.
     * A figure that is not a whole number is not shown as nought: the bill then reads as not heard.
     */
    const billOf = (row) => {
        if (!row.answer || !row.answer.block) return null;
        const shared = row.billShared;
        if (shared && (shared.bills > 1 || shared.sent > 1)) {
            const n = Math.max(shared.bills, shared.sent);
            return { key: "shared", sentence: `Billed with ${n - 1} other${n === 2 ? "" : "s"} of this account in this block: not told apart.` };
        }
        const b = row.billed;
        const cpu = b && whole(b.cpuNs);
        const added = b && whole(b.diskAdded);
        const removed = b && whole(b.diskRemoved);
        const net = b && whole(b.netBytes);
        const cost = b && whole(b.cost);
        if ([cpu, added, removed, net, cost].some((n) => n === undefined || n === null) || cpu < 0n || added < 0n || removed < 0n || net < 0n) return { key: "none", sentence: "Not heard on this device." };
        const disk = added === 0n && removed === 0n ? "none" : [added > 0n ? `+${bytesOf(added)}` : "", removed > 0n ? `-${bytesOf(removed)}` : ""].filter(Boolean).join(", ");
        return {
            key: "billed",
            lines: [
                ["CPU", ranFor(cpu)],
                ["Disk", disk],
                ["Network", bytesOf(net)],
                ["Fuel", cost < 0n ? `${grouped(-cost)} given back` : grouped(cost)],
            ],
        };
    };

    /** A size in bytes for a person: "812 bytes", "12.4 KiB", "3.0 MiB", "1.25 GiB". Never rounded up to the next unit's 1,024. */
    const sizeOf = (bytes) => {
        const n = Math.max(0, Math.trunc(Number(bytes) || 0));
        if (n < 1024) return `${n} ${n === 1 ? "byte" : "bytes"}`;
        const cut = (value, places) => (Math.floor(value * 10 ** places) / 10 ** places).toFixed(places);
        if (n < 1024 ** 2) return `${cut(n / 1024, 1)} KiB`;
        if (n < 1024 ** 3) return `${cut(n / 1024 ** 2, 1)} MiB`;
        return `${cut(n / 1024 ** 3, 2)} GiB`;
    };

    /** How long a transaction is kept, and how much space the records may use: what the person can choose. 0: no limit. */
    const KEEP_CHOICES = [[30, "30 days"], [90, "90 days"], [365, "1 year"], [0, "Always"]];
    const QUOTA_CHOICES = [[64 * 1024 ** 2, "64 MiB"], [256 * 1024 ** 2, "256 MiB"], [1024 ** 3, "1 GiB"], [0, "No limit"]];
    /** The choices with the one in force among them: a setting that is none of the list's is shown as what it is, never as its neighbour. */
    const choicesWith = (choices, value, name) => (choices.some(([v]) => v === value) ? choices : choices.concat([[value, name(value)]]));
    const keepChoices = (days) => choicesWith(KEEP_CHOICES, days, (d) => `${count(d)} ${d === 1 ? "day" : "days"}`);
    const quotaChoices = (quota) => choicesWith(QUOTA_CHOICES, quota, sizeOf);

    /**
     * WHAT THIS DEVICE HOLDS (issue 3069), as the supervisor counts it:
     *   bytes       the space the records use
     *   whole, pruned, remembered   how many transactions are held at each depth: all the bytes; the material
     *               points; the first half of the id and the date, which neither age nor the quota removes
     *   oldest      when the oldest record that is more than remembered was sent (ms); 0: none
     *   keepDays, quota   the person's two settings (0: no limit)
     *   kept        what the browser said of this storage: true (it keeps it), false (it may clear it); anything
     *               else: it was not asked, has no such call, or the call failed, which is NOT "may clear"
     * Answers the one line under the list, the bar's share (0 to 1; null with no quota) and the screen's lines.
     */
    const spaceOf = (space, now) => {
        const held = space.whole + space.pruned;
        const quota = space.quota > 0 ? space.quota : 0;
        return {
            line: `${sizeOf(space.bytes)} kept on this device`,
            used: quota ? `${sizeOf(space.bytes)} of ${sizeOf(quota)}` : sizeOf(space.bytes),
            share: quota ? Math.min(1, space.bytes / quota) : null,
            lines: [
                ["Whole", count(space.whole)],
                ["Pruned", count(space.pruned)],
                ["Hash and date only", count(space.remembered)],
                ["Oldest", held && space.oldest ? timeOf(space.oldest, now) : "none"],
                ["This browser", space.kept === true ? "keeps this storage" : space.kept === false ? "may clear this storage when it is short of space" : "does not say whether it keeps this storage"],
            ],
        };
    };

    /** How the dock says it runs, from its hello: "web" (a browser tab), "installed", "light", "full" (Home's own levels). Anything else, or a dock that does not say: undefined, and nothing is guessed. */
    const LEVELS = ["web", "installed", "light", "full"];
    const levelOf = (hello) => (hello && LEVELS.includes(hello.level) ? hello.level : undefined);

    /**
     * IN A BROWSER TAB, HISTORY MAY BE LOST (the owner's rule, issue 3069): the installed app and a full node are
     * what this is made for. Home says so once, for every app; this page says it of its own records, on the screen
     * of what it keeps. ONLY the dock's word "web" warns: not what the browser said of its storage (which has a
     * line of its own), and not a dock that does not say how it runs. Answers the warning, or null.
     */
    const warningOf = (level) => (level === "web" ? { sentence: "In a browser tab, your history may be lost.", more: "Install the app or run a full node to keep it.", press: "Ways to keep it" } : null);

    /**
     * A CHANGE OF THE TWO SETTINGS, before it is asked for. `removes`: it can take something away (a shorter time, a
     * smaller quota; 0 is no limit, so going TO 0 never removes), and Home puts that to the person first.
     */
    const changeOf = (space, keepDays, quota) => {
        if (keepDays === space.keepDays && quota === space.quota) return { same: true, removes: false, sentence: "" };
        const less = (next, was) => next !== was && next > 0 && (was === 0 || next < was);
        const removes = less(keepDays, space.keepDays) || less(quota, space.quota);
        return { same: false, removes, sentence: removes ? "This can remove records. Home asks you first. The hash and date of each stay." : "Nothing is removed by this." };
    };

    /** What each "i" says: one sentence, and the part of "How this works" it links to. */
    const TIPS = {
        head: { text: "Each transaction is written here before it leaves this browser.", to: "how-kept" },
        in: { text: "The network said these are in a block. That is its word: nothing here is proven yet.", to: "how-word" },
        notIn: { text: "The network said these were refused, failed or expired. That is its word too.", to: "how-word" },
        open: { text: "No block was named: still waiting, or no answer was recorded.", to: "how-open" },
        list: { text: "This browser only. Another browser or phone keeps a list of its own.", to: "how-device" },
        space: { text: "What is removed for age or space leaves its hash and date, to tell what you sent.", to: "how-space" },
        read: { text: "Read with the schema the service publishes today. It may have published another since this was sent.", to: "how-read" },
        bill: { text: "Told once to the payer's device, as the block is made. A device not listening has no bill.", to: "how-bill" },
    };

    /** What the page says while Home has its question up. */
    const ASKING = { sentence: "Home is asking you.", more: "Activity reads nothing until you answer." };

    const ways = { where, refusal, count, stateOf, titleOf, underOf, backgroundOf, pageOf, timeOf, tally, earlier, signedWith, clip, setOut, argumentsOf, keptOf, billOf, sizeOf, keepChoices, quotaChoices, spaceOf, levelOf, warningOf, changeOf, KEEP_CHOICES, QUOTA_CHOICES, TIPS, ASKING, WAITED_MS };
    if (typeof module === "object" && module.exports) module.exports = ways;
    else root.ActivityWays = ways;
})(typeof window === "undefined" ? globalThis : window);
