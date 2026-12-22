// THE PAGE. It draws what js/data.js answers (in the preview: data/mock.js) with the words js/ways.js decides.
// Three views in one page, by what follows `#`: the list, one transaction, and "How this works".
// Everything that comes from the log is put on the page as text, never as markup.
(function () {
    const ways = window.ActivityWays;
    const app = document.getElementById("app");
    let data = null;
    let who = null;
    let rows = [];
    let more = false;
    let shown = null; // what is shown in place of the list: { sentence, more?, detail?, leave? }
    let loading = false;
    let asking = false; // Home has its question up, and the reading waits on the person
    let space = null; // what this device holds and the person's two settings (js/data.js `space`); null: not read
    let level; // how the dock says it runs (js/data.js `level`): "web" is a browser tab; undefined: it does not say

    const el = (tag, props, kids) => {
        const node = document.createElement(tag);
        for (const [key, value] of Object.entries(props || {})) {
            if (value === undefined || value === null || value === false) continue;
            if (key === "class") node.className = value;
            else if (key === "text") node.textContent = value;
            else if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
            else node.setAttribute(key, value === true ? "" : value);
        }
        for (const kid of [].concat(kids || [])) if (kid) node.append(kid);
        return node;
    };
    /** Other words in a node that is there already: as text, in place of what it held. */
    const reword = (node, text) => node.replaceChildren(document.createTextNode(text));
    const MARKS = { ok: "✓", wait: "…", no: "×", alert: "!" };
    const mark = (kind) => (kind ? el("span", { class: `mark ${kind}`, "aria-hidden": "true", text: MARKS[kind] }) : null);

    /** An "i": one sentence, and a link to the part of "How this works" that says the rest. */
    let tipCount = 0;
    const tip = (key) => {
        const said = ways.TIPS[key];
        const id = `tip-${++tipCount}`;
        const bubble = el("span", { class: "tip", role: "tooltip", id }, [el("span", { text: `${said.text} ` }), el("a", { href: `#/how/${said.to}`, text: "How this works" })]);
        const button = el("button", {
            class: "i",
            type: "button",
            "aria-label": "More",
            "aria-describedby": id,
            "aria-expanded": "false",
            text: "i",
            onclick: (event) => {
                event.stopPropagation();
                const open = wrap.classList.toggle("open");
                button.setAttribute("aria-expanded", String(open));
            },
        });
        const wrap = el("span", { class: "hasi" }, [button, bubble]);
        return wrap;
    };
    const closeTips = () =>
        document.querySelectorAll(".hasi.open").forEach((open) => {
            open.classList.remove("open");
            open.querySelector(".i").setAttribute("aria-expanded", "false");
        });
    document.addEventListener("click", (event) => !event.target.closest(".tip") && closeTips());
    document.addEventListener("keydown", (event) => event.key === "Escape" && closeTips());

    const tile = (label, value, note, tipKey) => el("div", { class: "tile" }, [el("div", { class: "l" }, [el("span", { text: label }), tipKey ? tip(tipKey) : null]), el("div", { class: "v", text: value }), el("div", { class: "n", text: note })]);

    const rowLine = (row, now) => {
        const state = ways.stateOf(row, now);
        const title = ways.titleOf(row);
        return el("a", { class: `li ${state.key}`, href: `#/tx/${row.at}/${row.name}` }, [
            el("span", { class: "t", text: ways.timeOf(row.at, now) }),
            el("span", { class: "what" }, [el("span", { class: "w" }, [el("span", { text: title.title }), title.more ? el("span", { class: "plus", text: ` ${title.more}` }) : null]), el("span", { class: "s", text: ways.underOf(row) })]),
            el("span", { class: "r" }, [el("span", { class: state.mark === "alert" ? "chip bad" : "st" }, [mark(state.mark), el("span", { text: state.label })]), el("span", { class: "s", text: state.note })]),
        ]);
    };

    const sayView = (said) =>
        el("section", { class: "say" }, [
            el("h1", { text: said.sentence }),
            said.more ? el("p", { text: said.more }) : null,
            // (The one press that is said to Home as a press: the reading it starts may be put to the person again.)
            said.leave ? el("p", {}, [el("button", { class: "btn", type: "button", text: loading ? "Asking…" : "Ask me again", disabled: loading, onclick: () => load(false, true) })]) : null,
            said.leave ? el("p", {}, [el("a", { href: "#/how/how-leave", text: "Why it asks" })]) : null,
            said.detail ? el("details", {}, [el("summary", { text: "Details" }), el("p", { class: "mono", text: said.detail })]) : null,
        ]);

    /**
     * In a browser tab: this device's records may be lost, and the way out (the dock's own sheet of the ways to use
     * the network). Home says it once for every app; here it is said of what THIS page keeps, on that screen only.
     */
    const warning = () => {
        const said = ways.warningOf(level);
        if (!said) return null;
        return el("div", { class: "warn", role: "note" }, [
            mark("alert"),
            el("p", {}, [el("b", { text: said.sentence }), el("span", { text: ` ${said.more}` })]),
            data && data.improve ? el("button", { class: "btn", type: "button", text: said.press, onclick: () => void data.improve() }) : null,
        ]);
    };

    const listView = () => {
        const now = Date.now();
        if (asking) return sayView(ways.ASKING);
        if (shown) return sayView(shown);
        if (!rows.length && loading) return el("section", { class: "say quiet" }, [el("p", { text: "Reading…" })]);
        const head = el("div", { class: "head" }, [el("div", { class: "hh" }, [el("h1", { text: "Sent from this browser" }), tip("head")]), who ? el("p", { class: "sub" }, [el("span", { text: "as " }), el("b", { text: who })]) : null]);
        if (!rows.length)
            return el("section", {}, [head, el("div", { class: "empty" }, [el("p", { class: "w", text: "Nothing has been sent yet." }), el("p", { class: "s", text: "What you send from this browser will be listed here from now on." })])]);
        const t = ways.tally(rows, now);
        const of = more ? "of the latest" : "in all";
        return el("section", {}, [
            head,
            el("div", { class: "tiles" }, [
                tile("Sent", ways.count(t.sent), more ? "the latest" : "from this browser"),
                tile("In a block", ways.count(t.in), "the network's word", "in"),
                tile("Not in", ways.count(t.notIn), "the network's word", "notIn"),
                tile("Open", ways.count(t.open), of, "open"),
            ]),
            el("div", { class: "hh sec" }, [el("h2", { text: "Latest" }), tip("list")]),
            el("div", { class: "list" }, rows.map((row) => rowLine(row, now))),
            el("div", { class: "foot" }, [
                more ? el("button", { class: "btn", type: "button", text: loading ? "Reading…" : "Earlier", disabled: loading, onclick: () => load(true) }) : el("span", { class: "s", text: "That is all of it." }),
                el("button", { class: "btn quiet", type: "button", text: "Read again", disabled: loading, onclick: () => load(false) }),
            ]),
            space ? el("p", { class: "s kept" }, [el("a", { href: "#/storage", text: ways.spaceOf(space, now).line }), tip("space")]) : null,
        ]);
    };

    /**
     * WHAT THIS DEVICE HOLDS, AND THE PERSON'S TWO SETTINGS: how long a transaction is kept, and how much space
     * the records may use. A change is asked of the supervisor (js/data.js `keep`); one that can remove records
     * is put to the person by Home first, and the screen says so before the press.
     */
    const storageView = () => {
        const now = Date.now();
        const back = el("a", { class: "back", href: "#/", text: "‹ Activity" });
        if (!space) return el("section", { class: "one" }, [back, el("p", { class: "s", text: data && data.space ? "Reading…" : "This device does not say what it holds yet." })]);
        const said = ways.spaceOf(space, now);
        const pick = (id, label, choices, value) => {
            const select = el("select", { id, class: "pick" }, choices.map(([v, name]) => el("option", { value: String(v), text: name, selected: v === value })));
            return { select, row: el("div", { class: "kv" }, [el("dt", {}, [el("label", { for: id, text: label })]), el("dd", {}, [select])]) };
        };
        const keep = pick("keep-for", "Keep for", ways.keepChoices(space.keepDays), space.keepDays);
        const quota = pick("use-at-most", "Use at most", ways.quotaChoices(space.quota), space.quota);
        const note = el("p", { class: "s", role: "status" });
        const save = el("button", { class: "btn", type: "button", text: "Save", disabled: true });
        const chosen = () => ways.changeOf(space, Number(keep.select.value), Number(quota.select.value));
        const weigh = () => {
            const change = chosen();
            save.disabled = change.same;
            reword(note, change.sentence);
        };
        keep.select.addEventListener("change", weigh);
        quota.select.addEventListener("change", weigh);
        save.addEventListener("click", () => {
            if (chosen().same) return;
            save.disabled = true;
            reword(note, "Saving…");
            data.keep({ keepDays: Number(keep.select.value), quota: Number(quota.select.value) }, { asking: () => reword(note, "Home is asking you.") }).then(
                (now2) => {
                    space = now2;
                    draw();
                },
                (error) => {
                    reword(note, (error && error.shown && error.shown.sentence) || "The settings were not changed.");
                    save.disabled = false;
                },
            );
        });
        return el("section", { class: "one" }, [
            back,
            el("div", { class: "hh" }, [el("h1", { text: "Kept on this device" }), tip("space")]),
            warning(),
            el("p", { class: "used", text: said.used }),
            // (The browser's own measure: this page writes no style, and a bar's length would be one.)
            said.share === null ? null : el("meter", { class: "bar", min: "0", max: "1", value: said.share.toFixed(4), "aria-label": `${Math.round(said.share * 100)} percent of the space allowed`, text: said.used }),
            el("dl", { class: "card" }, said.lines.map(([label, value]) => pair(label, value))),
            el("h2", { text: "How long, and how much" }),
            el("dl", { class: "card" }, [keep.row, quota.row]),
            el("div", { class: "foot" }, [note, save]),
        ]);
    };

    const pair = (label, value, mono) => (value === undefined || value === null || value === "" ? null : el("div", { class: "kv" }, [el("dt", { text: label }), el("dd", { class: mono ? "mono" : "", text: String(value) })]));

    /**
     * ONE ACTION'S ARGUMENTS: the bytes the supervisor handed (`action.data`), and what the shared reader says of
     * them once the service's schema is read (js/data.js `read`). Drawn at once with the bytes, then again with
     * the reading. Text, all of it.
     */
    const argumentsView = (row, action) => {
        const holder = el("span", { class: "args" });
        const show = (reading) => {
            const shown = ways.argumentsOf(row, action, reading);
            holder.replaceChildren(
                ...[
                    shown.json !== undefined ? el("span", { class: "mono json", text: shown.json }) : null,
                    shown.note ? el("span", { class: "s" }, [el("span", { text: shown.note }), tip("read")]) : null,
                    shown.hex ? el("span", { class: "mono wrap", text: shown.hex }) : null,
                    shown.why ? el("span", { class: "s", text: shown.why }) : null,
                    shown.hash ? el("span", { class: "mono wrap", text: shown.hash }) : null,
                ].filter(Boolean),
            );
        };
        show(undefined);
        if (typeof action.data === "string" && data && data.read) data.read(action.service, action.method, action.data).then(show, (error) => show({ read: false, why: `The service's schema could not be read: ${(error && error.message) || error}` }));
        return holder;
    };

    const rowView = (at, name) => {
        const now = Date.now();
        const back = el("a", { class: "back", href: "#/", text: "‹ Activity" });
        const holder = el("section", { class: "one" }, [back, el("p", { class: "s", text: "Reading…" })]);
        const found = rows.find((r) => r.at === at && r.name === name);
        const draw = (row, bytes, read) => {
            if (!row) return holder.replaceChildren(back, el("p", { text: "That transaction is not in this browser's log." }));
            const bill = ways.billOf(row);
            const state = ways.stateOf(row, now);
            const title = ways.titleOf(row);
            const answer = row.answer || {};
            // (`replaceChildren` writes a missing part as the word "null": only the parts that are there are handed to it.)
            const parts = [
                back,
                el("div", { class: "hh" }, [el("h1", { text: title.title }), title.more ? el("span", { class: "plus", text: title.more }) : null]),
                el("p", { class: "statline" }, [el("span", { class: state.mark === "alert" ? "chip bad" : "st" }, [mark(state.mark), el("span", { text: state.label })]), el("span", { class: "s", text: ` ${state.note}` })]),
                el("dl", { class: "card" }, [
                    pair("Sent", new Date(row.at).toLocaleString()),
                    pair("From the page of", ways.pageOf(row)),
                    ways.backgroundOf(row) ? pair("In the background", ways.backgroundOf(row)) : null,
                    row.as ? pair("Acting as", row.as) : null,
                    pair("To", row.to),
                    pair("Id", row.id || "could not be read", true),
                    row.unread ? pair("Why not", row.unread) : null,
                    pair("Size", `${ways.count(row.size)} bytes · ${row.claims} claim${row.claims === 1 ? "" : "s"} · ${row.proofs} signature${row.proofs === 1 ? "" : "s"}`),
                    pair("Kept here", ways.keptOf(row)),
                ].concat(ways.signedWith(row).map(([label, value]) => pair(label, value, true)))),
                el("h2", { text: row.actionCount === 1 ? "The action" : `The ${ways.count(row.actionCount)} actions` }),
                el("div", { class: "list" }, row.actions.map((a, i) => el("div", { class: "li flat" }, [el("span", { class: "t", text: String(i + 1) }), el("span", { class: "what" }, [el("span", { class: "w", text: `${a.service} · ${a.method}` }), el("span", { class: "s", text: `sent as ${a.sender} · ${ways.count(a.size)} bytes of arguments` }), read ? argumentsView(row, a) : null]), el("span", {})]))),
                row.actionCount > row.actions.length ? el("p", { class: "s", text: `and ${ways.count(row.actionCount - row.actions.length)} more, not listed.` }) : null,
                el("h2", { text: "What the network answered" }),
                row.answer && row.answer.status
                    ? el("dl", { class: "card" }, [
                          pair("Answered", `${new Date(answer.at).toLocaleString()} · after ${((answer.at - row.at) / 1000).toFixed(1)} s`),
                          pair("Outcome", [answer.outcome, answer.level ? `at ${answer.level}` : "", answer.status !== 200 ? `status ${answer.status}` : ""].filter(Boolean).join(" · ")),
                          answer.block ? pair("Block", ways.count(answer.block.number)) : null,
                          answer.block ? pair("Block id", answer.block.id, true) : null,
                          pair("Its words", answer.error),
                          answer.action ? pair("Refused at", [answer.action.service, answer.action.method].filter(Boolean).join(" · ")) : null,
                          row.differs ? pair("Id it named", answer.id, true) : null,
                      ])
                    : el("p", { class: "s", text: "No answer was recorded in this browser." }),
                el("p", { class: "s" }, [el("span", { text: "The answer is the network's word. " }), el("a", { href: "#/how/how-word", text: "How this works" })]),
                bill ? el("div", { class: "hh sec" }, [el("h2", { text: "What it was billed" }), tip("bill")]) : null,
                bill && bill.lines ? el("dl", { class: "card" }, bill.lines.map(([label, value]) => pair(label, value))) : null,
                bill && bill.sentence ? el("p", { class: "s", text: bill.sentence }) : null,
                bytes ? el("details", {}, [el("summary", { text: "The bytes that were sent" }), el("p", { class: "mono wrap", text: bytes })]) : null,
            ];
            holder.replaceChildren(...parts.filter(Boolean));
        };
        draw(found, null, false);
        // (The one row is read again for its bytes and each action's; a row opened by its address alone is read here
        // for the first time. Only what that reading handed is said of the arguments: before it, nothing is.)
        if (data) data.row(at, name).then((row) => draw(row || found, row && row.bytes, Boolean(row)), () => undefined);
        return holder;
    };

    const HOW = [
        ["how-kept", "What is written down", ["Every transaction this browser sends as you is written down before it leaves: the bytes that are sent, the time, and the app whose page sent it.", "What a row says of a transaction is read from those bytes: its id, each action's account and method, and the block it named when it was signed. It is not an app's description of what it did."]],
        ["how-word", "The network's word", ["When the network answers, the answer is added to the row: in a block and which one, refused and why, or expired.", "That answer is the network's word. Nothing on this page is proven yet. A proof that the block holds your transaction, checked in this browser, is being built; this page will show it beside the answer."]],
        ["how-open", "Open rows", ["A row is open while no block was named for it: the answer has not come, none was recorded because the page was closed first, or the network said it stopped waiting.", "An open transaction may still be applied. Its id is on its row, so it can be looked for later."]],
        ["how-device", "This browser only", ["The log is kept in this browser, by the network's supervisor, under your account. Another browser, or a phone, keeps its own.", "Signing out keeps it. \"Erase what this browser kept\" on the sign-in page removes it. The newest 5,000 rows are kept."]],
        ["how-read", "What an action says", ["Each action's arguments are read from the bytes that were sent, with the schema its service publishes on this network.", "That is the schema published today. A service may have published another since the transaction was sent, and the names shown are then today's.", "Where a service publishes none, or the bytes do not fit it, the bytes are shown as they are.", "A transaction of up to 1 MiB is written down whole. Of a larger one the material points are kept: every action, who sent it, and its arguments unless they are large. A large argument is kept as its size and its SHA-256, and the transaction's own id is always kept. Installed as an app, this browser keeps everything."]],
        ["how-bill", "What it was billed", ["The network tells the account that pays, once, as the block is made: how long the transaction ran, the bytes it added and removed, its size, and what that cost in fuel, counted in the fuel token's smallest unit.", "That bill names no transaction. This browser puts it on a row only when it is certain whose it is: one bill was heard for the block, and one transaction sent from here is in it. With more of either, the row says they were not told apart.", "A browser that was not listening has no bill, and the network keeps none unless the account asked it to."]],
        ["how-space", "What is kept, and for how long", ["You choose how long a transaction is kept and how much space the records may use. Both are settings of this browser, for your account.", "When the space is used up, the oldest transactions that are held whole are cut down to their material points first. After that, and when a transaction is older than you chose, it is removed.", "What is removed leaves two things that are never removed: the first half of its id and the date it was sent. With them this browser can still tell a transaction it sent from one it did not."]],
        ["how-leave", "Who can read it", ["No app can read the log until you say so, this one included, and an app does not see even the rows it sent itself.", "Home asks you once, the first time an app wants to read it. After that the switch is in Home, under Settings, Apps: for one app and your account on this device, and you take it back in the same place."]],
    ];
    const howView = (at) => {
        const view = el("section", { class: "how" }, [el("a", { class: "back", href: "#/", text: "‹ Activity" }), el("h1", { text: "How this works" })].concat(HOW.flatMap(([id, title, paras]) => [el("h2", { id, text: title })].concat(paras.map((p) => el("p", { text: p }))))));
        setTimeout(() => {
            const target = at && document.getElementById(at);
            if (target) target.scrollIntoView();
            else window.scrollTo(0, 0);
        }, 0);
        return view;
    };

    const draw = () => {
        closeTips();
        const parts = location.hash.replace(/^#\/?/, "").split("/");
        const view = parts[0] === "tx" && parts[2] ? rowView(Number(parts[1]), parts[2]) : parts[0] === "how" ? howView(parts[1]) : parts[0] === "storage" ? storageView() : listView();
        app.replaceChildren(view);
        app.setAttribute("aria-busy", String(loading && !rows.length && !shown));
    };

    /**
     * Reads the newest rows again, or (`earlier`) those before the last one shown. `pressed`: the person pressed
     * "Ask me again", which is the only reading said to Home as following a press.
     */
    const load = (earlier, pressed) => {
        if (!data || loading) return;
        loading = true;
        draw();
        // (Two rows can be of the same millisecond: the last row's own time is asked for again, and what is shown
        // already is left out, see `ways.earlier`.)
        const before = earlier && rows.length ? rows[rows.length - 1].at + 1 : undefined;
        const how = {
            pressed: pressed === true,
            asking: () => {
                asking = true;
                draw();
            },
        };
        data.rows(before, how).then(
            (said) => {
                rows = earlier ? ways.earlier(rows, said.rows) : said.rows;
                more = said.more;
                shown = null;
                if (!earlier) readSpace();
            },
            (error) => {
                // (Earlier rows that could not be read leave what is shown as it is.)
                if (!earlier) shown = (error && error.shown) || { sentence: "The log could not be read just now." };
            },
        ).then(() => {
            loading = false;
            asking = false;
            draw();
        });
    };

    /** What this device holds, read after the rows and never before them (it is the same leave). Not read: the line is left out. */
    const readSpace = () =>
        data.space &&
        data.space().then(
            (said) => {
                space = said;
                draw();
            },
            () => undefined,
        );

    const start = () => {
        if (data || !window.ActivityData) return;
        data = window.ActivityData;
        data.who().then((account) => {
            who = account;
            draw();
        }, () => undefined);
        if (data.level)
            data.level().then((said) => {
                level = said;
                draw();
            }, () => undefined);
        load(false);
    };
    window.addEventListener("activity-data", start);
    window.addEventListener("hashchange", draw);
    // Shown again after being in the back: read once. Nothing is read on a timer.
    document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && !location.hash.replace(/^#\/?/, "") && load(false));
    loading = true;
    draw();
    loading = false;
    start();
})();
