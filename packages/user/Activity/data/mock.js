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
        row(3, 54 * min, "wallet", [["tokens", "credit", 61]], ok(54 * min, 4812345, "final"), { state: "final" }),
        row(4, 69 * min, "mining", [["mining", "claim", 9]], ok(69 * min, 4811430), { state: "in-block", shell: "home", background: true, words: "Claim what was mined" }),
        row(5, 161 * min, "wallet", [["tokens", "credit", 61]], { at: now - 161 * min + 9000, status: 200, level: "block", outcome: "expired", error: "the transaction expired" }, { state: "not-in" }),
        row(6, 178 * min, "wallet", [["tokens", "credit", 61], ["tokens", "debit", 40], ["vserver", "refill", 12]], ok(178 * min, 4804611), { state: "in-block" }),
        row(7, 26 * 60 * min, "teams", [["teams", "post", 320]], { at: now - 26 * 60 * min + 400, status: 500, error: "you are not a member of this team", cause: "service", action: { index: 0, service: "teams", method: "post" } }, { state: "not-in" }),
        row(8, 27 * 60 * min, "home", [["auth-sig", "setKey", 70]], { at: now - 27 * 60 * min + 30000, status: 503, outcome: "wait_ended", error: "the node is stopping" }, { state: "unknown", path: "owner" }),
        row(9, 50 * 60 * min, "wallet", [["tokens", "credit", 61]], ok(50 * 60 * min, 4712001), { state: "in-block" }),
    ];
    // What a node, or a page that sent a transaction, could put where the page shows words.
    const MARKUP = '<img src=x onerror="document.title=\'owned\'"><script>document.title="owned"</script>';
    const hostile = [
        row(20, 3 * min, MARKUP, [[MARKUP, MARKUP, 5]], { at: now - 3 * min + 500, status: 500, outcome: MARKUP, level: MARKUP, error: MARKUP, block: { number: 7, id: MARKUP }, id: MARKUP, action: { index: 0, service: MARKUP, method: MARKUP } }, { state: "not-in", differs: true, to: MARKUP, id: MARKUP, unread: MARKUP, as: MARKUP, background: true, words: MARKUP, name: "abc" }),
    ];
    // What the supervisor files of a bill, and what the shared reader says of an action's bytes, made up here.
    const bill = (cpuNs, diskAdded, diskRemoved, netBytes, cost) => ({ billed: { cpuNs: String(cpuNs), netBytes: String(netBytes), diskAdded: String(diskAdded), diskRemoved: String(diskRemoved), cost: String(cost) } });
    Object.assign(all[1], bill(1834207, 96, 0, 226, 4100));
    Object.assign(all[2], bill(912455, 0, 0, 241, 1900));
    Object.assign(all[3], { billShared: { bills: 2, sent: 2 } });
    Object.assign(all[5], bill(2671090, 148, 61, 352, -250));
    const READINGS = {
        "ex/order": { read: true, json: '{"market":"psi/btc","side":"buy","price":{"value":4812345678901234567},"amount":{"value":250000},"good_until":1797897005}' },
        "tokens/credit": { read: true, json: '{"token_id":1,"debitor":"bob","amount":{"value":18446744073709551615},"memo":"rent, \\"December\\""}' },
        "tokens/debit": { read: false, why: 'The arguments do not read as the schema\'s "debit": the bytes end before the member "memo".' },
        "mining/claim": { read: true, json: "{}" },
        "vserver/refill": { read: false, why: 'The service\'s schema has no action "refill".' },
        "teams/post": { read: false, why: "The service publishes no schema, so its arguments cannot be read." },
    };
    const read = (service, method) => new Promise((resolve) => setTimeout(() => resolve(state === "hostile" ? (service.length % 2 ? { read: true, json: JSON.stringify({ memo: MARKUP }) } : { read: false, why: MARKUP }) : READINGS[`${service}/${method}`] || { read: false, why: "The service publishes no schema, so its arguments cannot be read." }), 250));
    // The one row asked for: the bytes, and each action's (none for a transaction too large to have been kept).
    const one = (found) => {
        if (!found) return null;
        // (A transaction too large to be kept whole: its small arguments, and of a large one the size and the hash.)
        if (found.pruned) return Object.assign({}, found, { actions: found.actions.map((a, i) => Object.assign({}, a, a.size > 16 * 1024 ? { pruned: { size: a.size, hash: state === "hostile" ? MARKUP : hex(32, i + 91) } } : { data: hex(a.size, i + 3) })) });
        return Object.assign({}, found, { bytes: state === "hostile" ? MARKUP : hex(240, found.at & 0xff), actions: found.actions.map((a, i) => Object.assign({}, a, { data: state === "hostile" ? MARKUP : hex(a.size, i + 3) })) });
    };
    Object.assign(all[8], { size: 1340112, pruned: true, actionCount: 2, actions: [{ sender: "alice", service: "tokens", method: "credit", size: 61 }, { sender: "alice", service: "sites", method: "storeSys", size: 1339800 }] });
    // What this device holds and the person's two settings, made up; a change that can remove waits on "Home".
    let held = { bytes: 13002547, whole: 1180, pruned: 3, remembered: 9412, oldest: now - 61 * 24 * 60 * min, keepDays: 0, quota: 256 * 1024 * 1024, kept: false };
    // (`?state=installed`: the installed app, whose storage the browser keeps. `?state=nolevel`: a dock that does not say how it runs.)
    if (state === "installed") Object.assign(held, { kept: true, quota: 0 });
    const level = () => Promise.resolve(state === "installed" ? "installed" : state === "nolevel" ? undefined : "web");
    let improveAsked = 0;
    const improve = () => void (document.title = `Activity (the dock was asked for its sheet ${++improveAsked}x)`);
    const space = () => new Promise((resolve) => setTimeout(() => resolve(Object.assign({}, held)), 150));
    const keep = (next, how) =>
        new Promise((resolve, reject) => {
            const change = ways.changeOf(held, next.keepDays, next.quota);
            if (change.removes && how && how.asking) setTimeout(how.asking, 100);
            setTimeout(() => {
                if (state === "nokeep") return reject(Object.assign(new Error("no"), { shown: { sentence: "You said no: nothing was changed." } }));
                // (A shorter time removes the older ones here, so the figures move as they would.)
                held = Object.assign({}, held, next, next.keepDays && next.keepDays < 61 ? { whole: 412, remembered: held.remembered + held.whole - 412, bytes: 4100233, oldest: now - (next.keepDays - 1) * 24 * 60 * min } : {});
                resolve(Object.assign({}, held));
            }, change.removes ? 900 : 200);
        });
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
        row: (at, name) => Promise.resolve(one(all.concat(hostile).find((r) => r.at === at && r.name === name))),
        read,
        space,
        keep,
        level,
        improve,
    };
    window.dispatchEvent(new Event("activity-data"));
})();
