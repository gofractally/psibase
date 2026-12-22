// MADE-UP ROWS, in place of site/js/data.js, for looking at the page with no network behind it (tools/preview.sh).
// The same two calls, answered from a list written here. `?state=` in the address picks what the page is shown:
// rows (default), empty, leave (no leave given), ask (Home's question is up, then answered yes), away (Home does
// not pass the log yet), hostile (every word of a row is markup: the page must show it as the text it is).
(function () {
    const ways = window.ActivityWays;
    const state = new URLSearchParams(location.search).get("state") || "rows";
    const now = Date.now();
    const min = 60 * 1000;
    const hex = (n, seed) => Array.from({ length: n }, (_, i) => ((seed * 31 + i * 17) & 0xff).toString(16).padStart(2, "0")).join("");
    const block = (number) => ({ number, id: hex(32, number) });
    const row = (i, ago, app, actions, answer, more) =>
        Object.assign(
            {
                name: hex(12, i),
                at: now - ago,
                path: "plugin",
                app,
                account: "alice",
                to: "https://transact.psi.example",
                id: hex(32, i + 7),
                actions: actions.map(([service, method, size]) => ({ sender: "alice", service, method, size })),
                actionCount: actions.length,
                tapos: { expiration: Math.floor((now - ago) / 1000) + 8, refBlockIndex: (i * 37) & 0xff, refBlockSuffix: 0x9a3c0000 + i, flags: 0 },
                claims: 1,
                proofs: 1,
                size: 180 + actions.length * 60,
                answer,
                differs: false,
            },
            more || {},
        );
    const ok = (ago, number, level) => ({ at: now - ago + 900, status: 200, level: level || "block", outcome: "ok", block: block(number) });
    const all = [
        row(1, 40 * 1000, "ex", [["ex", "order", 46]], undefined, { state: "sent" }),
        row(2, 22 * min, "ex", [["ex", "order", 46]], ok(22 * min, 4814262), { state: "in-block", shell: "home" }),
        // (Applied as alice, and not sent from this browser: only its id and the block are known.)
        { name: hex(12, 40), at: now - 31 * min, path: "elsewhere", app: "", account: "alice", to: "", id: hex(32, 47), actions: [], actionCount: 0, claims: 0, proofs: 0, size: 0, applied: { block: 4813720, at: now - 31 * min }, state: "in-block", differs: false },
        row(3, 54 * min, "wallet", [["tokens", "credit", 61]], ok(54 * min, 4812345, "final"), { state: "final" }),
        row(4, 69 * min, "mining", [["mining", "claim", 9]], ok(69 * min, 4811430), { state: "in-block", shell: "home", background: true, words: "Claim what was mined" }),
        row(5, 161 * min, "wallet", [["tokens", "credit", 61]], { at: now - 161 * min + 9000, status: 200, level: "block", outcome: "expired", error: "the transaction expired" }, { state: "not-in" }),
        row(6, 178 * min, "wallet", [["tokens", "credit", 61], ["tokens", "debit", 40], ["vserver", "refill", 12]], ok(178 * min, 4804611), { state: "in-block" }),
        row(7, 26 * 60 * min, "teams", [["teams", "post", 320]], { at: now - 26 * 60 * min + 400, status: 500, error: "you are not a member of this team", cause: "service", action: { index: 0, service: "teams", method: "post" } }, { state: "not-in" }),
        row(8, 27 * 60 * min, "home", [["auth-sig", "setKey", 70]], { at: now - 27 * 60 * min + 30000, status: 503, outcome: "wait_ended", error: "the node is stopping" }, { state: "unknown", path: "owner" }),
        // (No answer was recorded, the page ended first; the network's event named it since.)
        row(9, 50 * 60 * min, "wallet", [["tokens", "credit", 61]], undefined, { state: "in-block", applied: { block: 4712001, at: now - 50 * 60 * min + 1200 } }),
    ];
    // What a node, or a page that sent a transaction, could put where the page shows words.
    const MARKUP = '<img src=x onerror="document.title=\'owned\'"><script>document.title="owned"</script>';
    const hostile = [
        row(20, 3 * min, MARKUP, [[MARKUP, MARKUP, 5]], { at: now - 3 * min + 500, status: 500, outcome: MARKUP, level: MARKUP, error: MARKUP, block: { number: 7, id: MARKUP }, id: MARKUP, action: { index: 0, service: MARKUP, method: MARKUP } }, { state: "not-in", differs: true, to: MARKUP, id: MARKUP, unread: MARKUP, as: MARKUP, background: true, words: MARKUP, name: "abc" }),
    ];
    const refuse = (code, message) => Promise.reject(Object.assign(new Error(message), { shown: ways.refusal(code, message) }));
    let asked = false;
    const rows = (before, how) => {
        if (state === "leave") return refuse("no-leave", "");
        // (The first reading waits on the person, as under Home; `?state=ask&for=<ms>` says how long.)
        if (state === "ask" && !asked) {
            asked = true;
            if (how && how.asking) how.asking();
            const wait = Number(new URLSearchParams(location.search).get("for")) || 1500;
            return new Promise((resolve) => setTimeout(() => resolve(rows(before, how)), wait));
        }
        if (state === "away") return refuse("unavailable", "this supervisor has no call that reads the log of what was sent");
        if (state === "empty") return Promise.resolve({ rows: [], more: false });
        const older = (state === "hostile" ? hostile : all).filter((r) => before === undefined || r.at < before);
        return new Promise((resolve) => setTimeout(() => resolve({ rows: older.slice(0, 6), more: older.length > 6 }), 120));
    };
    window.ActivityData = {
        who: () => Promise.resolve("alice"),
        rows,
        row: (at, name) => Promise.resolve(Object.assign({}, all.concat(hostile).find((r) => r.at === at && r.name === name) || null, { bytes: state === "hostile" ? MARKUP : hex(240, at & 0xff) })),
    };
    window.dispatchEvent(new Event("activity-data"));
})();
