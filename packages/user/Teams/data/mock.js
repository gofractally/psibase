// THE DATA LAYER, WITH MADE-UP ANSWERS (Phase 1). The page (app.js) asks
// only what is declared here; the app's client plugin answers the same
// calls with the same shapes when it is built. Nothing is sent anywhere.
//
// Every call returns a promise. A change is told to the page by `on`:
//   "changed" { team, conversation }   lines of a conversation changed
//   "teams"                            the list of teams, or a team's lists
//   "presence" { account, here }
(function () {
    "use strict";
    const ME = "dan";
    const MIN = 60_000;
    const HOUR = 60 * MIN;
    const DAY = 24 * HOUR;
    // A fixed "now" so that the pictures of the mock do not change by the hour.
    const NOW = Date.UTC(2026, 11, 14, 21, 40);
    let clock = NOW;
    // The made-up team's time: NOW when the page was loaded, and running with the page's clock from there.
    const loaded = Date.now();
    const now = () => NOW + (Date.now() - loaded);
    let nextId = 1000;
    const id = () => `m${nextId++}`;

    const people = {
        dan: { account: "dan", name: "Dan Larimer", here: true },
        mona: { account: "mona", name: "Mona Reyes", here: true },
        james: { account: "james", name: "James Mart", here: true },
        john: { account: "john", name: "John Williamson", here: false },
        steven: { account: "steven", name: "Steven Brendtro", here: true },
        vadim: { account: "vadim", name: "Vadim Soto", here: false },
        aiko: { account: "aiko", name: "Aiko Tan", here: false },
    };

    // A picture drawn here (no file, no outside address): a small chart.
    const chart = (hue) =>
        "data:image/svg+xml," +
        encodeURIComponent(
            `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 480 270"><rect width="480" height="270" fill="hsl(${hue} 30% 16%)"/>` +
                `<g fill="none" stroke-linecap="round" stroke-linejoin="round" stroke-width="5">` +
                `<path stroke="hsl(${hue} 70% 60%)" d="M30 220L110 170 190 185 270 110 350 130 450 50"/>` +
                `<path stroke="hsl(${(hue + 60) % 360} 70% 65%)" d="M30 235L110 215 190 200 270 180 350 150 450 140"/></g>` +
                `<g fill="hsl(${hue} 20% 40%)"><rect x="30" y="246" width="420" height="2"/></g></svg>`,
        );

    const line = (author, ago, text, more) => Object.assign({ id: id(), author, at: NOW - ago, text, edited: false, reactions: [], pictures: [], mentions: [], thread: null, also: false, parent: null }, more);

    const dev = [
        line("james", 2 * DAY + 5 * HOUR, "Merged the sign-in change. The walk is green on both nodes."),
        line("mona", 2 * DAY + 4 * HOUR, "Read it. One question in the thread.", {}),
        line("john", DAY + 6 * HOUR, "Spec for how apps talk to each other: https://docs.fractally.example/apps/interaction", { reactions: [{ emoji: "👀", by: ["mona", "dan"] }] }),
        line("steven", DAY + 3 * HOUR, "Storage figures after last night's run.", { pictures: [{ name: "storage.svg", src: chart(170), width: 480, height: 270 }], reactions: [{ emoji: "🎉", by: ["james", "mona", "john"] }, { emoji: "👍", by: ["dan"] }] }),
        line("mona", 5 * HOUR, "@dan the invite page needs your look before we ship it.", { mentions: ["dan"], edited: true }),
        line("dan", 4 * HOUR + 40 * MIN, "Looking now."),
        line("dan", 4 * HOUR + 39 * MIN, "Two small things, both in the thread."),
        line("james", 50 * MIN, "Release notes are drafted. Anything to add?", { reactions: [{ emoji: "✅", by: ["steven"] }] }),
    ];
    // Threads: replies name their parent; `also` says the reply was sent to the channel too.
    const replies = [
        line("dan", 4 * HOUR + 30 * MIN, "The button says Join before the person has a name. Ask for the name first.", { parent: dev[4].id }),
        line("mona", 4 * HOUR + 10 * MIN, "Agreed. Changing it today.", { parent: dev[4].id, also: true, reactions: [{ emoji: "🙏", by: ["dan"] }] }),
        line("mona", 2 * DAY + 3 * HOUR, "Does the old link still open?", { parent: dev[0].id }),
    ];

    const conversations = {
        "t1/dev": dev.concat(replies),
        "t1/general": [
            line("aiko", 3 * DAY, "Welcome @steven to the team!", { mentions: ["steven"], reactions: [{ emoji: "👋", by: ["mona", "james", "dan", "john"] }] }),
            line("steven", 3 * DAY - 20 * MIN, "Glad to be here."),
            line("john", 6 * HOUR, "@dan the team call moves to Thursday this week.", { mentions: ["dan"] }),
        ],
        "t1/random": [line("vadim", 8 * HOUR, "Coffee machine on the third floor is fixed.", { reactions: [{ emoji: "☕", by: ["james"] }] })],
        "t1/frontend": [line("mona", 9 * HOUR, "Narrow layout is done for the sidebar."), line("aiko", 7 * HOUR, "Dark palette too.", { pictures: [{ name: "dark.svg", src: chart(260), width: 480, height: 270 }] })],
        "t1/@mona": [line("mona", 3 * HOUR, "Can you review the invite page today?"), line("dan", 2 * HOUR + 50 * MIN, "Yes, after lunch.")],
        "t1/@james": [line("james", DAY, "Sent you the build log.")],
        "t1/@john": [],
        "t1/@steven": [line("steven", 2 * DAY, "Thanks for the pointer.")],
        "t2/general": [line("aiko", DAY, "First post in the new team.")],
    };

    const teams = [
        {
            id: "t1",
            name: "Fractally",
            mine: true,
            members: ["dan", "mona", "james", "john", "steven", "vadim", "aiko"],
            channels: [
                { id: "dev", name: "dev", about: "Building the thing", members: ["dan", "mona", "james", "john", "steven"], joined: true },
                { id: "random", name: "random", about: "Everything else", members: ["dan", "vadim", "james"], joined: true },
                { id: "frontend", name: "frontend", about: "Pages and how they look", members: ["dan", "mona", "aiko"], joined: true },
                { id: "general", name: "general", about: "For the whole team", members: ["dan", "mona", "james", "john", "steven", "vadim", "aiko"], joined: true },
            ],
            direct: ["mona", "james", "john", "steven"],
        },
        { id: "t2", name: "Garden Club", mine: false, members: ["dan", "aiko"], channels: [{ id: "general", name: "general", about: "For the whole team", members: ["dan", "aiko"], joined: true }], direct: [] },
    ];

    const unread = { "t1/general": 1, "t1/@mona": 1 };
    const saved = new Set([dev[2].id]);
    const drafts = { "t1/frontend": "The tab bar should" };
    const handlers = {};
    const tell = (name, detail) => (handlers[name] || []).forEach((h) => h(detail || {}));
    const soon = (value) => new Promise((resolve) => setTimeout(() => resolve(value), 0));
    const copy = (value) => JSON.parse(JSON.stringify(value));
    const key = (team, conversation) => `${team}/${conversation}`;
    const teamOf = (team) => teams.find((t) => t.id === team);

    // HOW LONG A CONVERSATION KEEPS ITS MESSAGES, as the plugin has it (client-plugin/src/fold.rs): the changes of
    // the limit in order, each [at, days, by] (0 days: forever). Nothing older than the latest line any limit drew
    // while it stood is shown, and a thread goes with its first message.
    const DAY_MS = 24 * 60 * 60 * 1000;
    const limits = {};
    const makers = { "t1/general": "dan", "t1/dev": "james", "t1/random": "dan", "t1/frontend": "mona", "t2/general": "aiko" };
    const managersOf = (team, conversation) => (conversation.startsWith("@") ? [ME, conversation.slice(1)] : [...new Set([makers[key(team, conversation)], makers[key(team, "general")]].filter(Boolean))]);
    const cutoffOf = (team, conversation) => {
        const changes = limits[key(team, conversation)] || [];
        const at_now = Math.max(clock, now());
        let line = 0;
        changes.forEach(([at, days], i) => {
            if (!days || at > at_now) return;
            const stoodUntil = i + 1 < changes.length ? Math.min(changes[i + 1][0], at_now) : at_now;
            line = Math.max(line, stoodUntil - days * DAY_MS);
        });
        return line;
    };
    /** The lines of a conversation that are inside its limit, with a line for each change of the limit. */
    const kept = (team, conversation) => {
        const all = conversations[key(team, conversation)] || [];
        const line = cutoffOf(team, conversation);
        const gone = new Set(all.filter((l) => l.at < line).map((l) => l.id));
        const changes = (limits[key(team, conversation)] || []).filter(([at]) => at >= line).map(([at, days, by], i) => Object.assign(copy(blank), { id: `k-${conversation}-${i}`, author: by, at, history: days }));
        return all.filter((l) => l.at >= line && !gone.has(l.parent)).concat(changes).sort((a, b) => a.at - b.at);
    };
    const blank = { text: "", edited: false, reactions: [], pictures: [], mentions: [], thread: null, also: false, parent: null, history: null };

    /** A line as the page is given it: with what its thread holds, for a line that has answers. */
    const dressed = (all, l) => {
        const answers = all.filter((r) => r.parent === l.id);
        const out = copy(l);
        out.saved = saved.has(l.id);
        out.thread = answers.length ? { count: answers.length, last: answers[answers.length - 1].at, people: [...new Set(answers.map((r) => r.author))] } : null;
        return out;
    };

    window.TeamsData = {
        sample: true,
        start: async () => ({ ask: true }),
        /** The preview has no network library: the field is given its example and its label, and no more. (The app's own layer uses the library's `quietField`.) */
        field(input, which) {
            const words = window.TeamsWays.FIELDS[which];
            input.setAttribute("placeholder", words.example);
            input.setAttribute("aria-label", words.label);
            return input;
        },
        /**
         * Sample data only: a teammate writes now (the preview's walk uses it to see what an arrival does to the
         * page). `mentions`: the accounts it names. One written to the conversation itself waits until it is seen.
         */
        arrive(team, conversation, author, text, parent, mentions) {
            clock = Math.max(clock + 1000, now());
            (conversations[key(team, conversation)] = conversations[key(team, conversation)] || []).push(Object.assign(line(author, 0, text), { at: clock, parent: parent || null, mentions: mentions || [] }));
            if (!parent) unread[key(team, conversation)] = (unread[key(team, conversation)] || 0) + 1;
            tell("changed", { team, conversation });
        },
        /**
         * Sample data only: what the app's icon would count, as the plugin counts it (client-plugin/src/badge.rs):
         * the conversations addressed to the person that wait, each one. A direct one; a channel where a message
         * that waits names them.
         */
        badge() {
            let count = 0;
            for (const [where, waits] of Object.entries(unread)) {
                const [team, conversation] = [where.slice(0, where.indexOf("/")), where.slice(where.indexOf("/") + 1)];
                const waiting = kept(team, conversation)
                    .filter((l) => !l.parent || l.also)
                    .slice(-waits);
                if (waits > 0 && (conversation.startsWith("@") || waiting.some((l) => l.mentions.includes(ME)))) count++;
            }
            return { count };
        },
        on(name, handler) {
            (handlers[name] = handlers[name] || []).push(handler);
        },
        session: () => soon({ account: ME, name: people[ME].name }),
        teams: () => soon(teams.map((t) => ({ id: t.id, name: t.name }))),
        team(team) {
            const t = teamOf(team);
            if (!t) return soon(null);
            return soon({
                id: t.id,
                name: t.name,
                mine: t.mine,
                people: t.members.map((a) => copy(people[a])),
                channels: t.channels.map((c) => ({ id: c.id, name: c.name, about: c.about, joined: c.joined, members: c.members.slice(), unread: unread[key(team, c.id)] || 0, draft: !!drafts[key(team, c.id)] })),
                direct: t.direct.map((a) => ({ id: `@${a}`, account: a, name: people[a].name, here: people[a].here, unread: unread[key(team, `@${a}`)] || 0 })),
            });
        },
        /**
         * The lines of a conversation, oldest first. A reply is in it only if it was also sent to the conversation.
         * `seen`: the page draws the conversation for the person now, which is what reads it.
         */
        lines(team, conversation, seen) {
            const all = kept(team, conversation);
            if (seen === true) delete unread[key(team, conversation)];
            return soon(all.filter((l) => !l.parent || l.also).map((l) => dressed(all, l)));
        },
        thread(team, conversation, root) {
            const all = kept(team, conversation);
            const first = all.find((l) => l.id === root);
            return soon(first ? { root: dressed(all, first), replies: all.filter((l) => l.parent === root).map((l) => dressed(all, l)) } : null);
        },
        /** Every thread of the team the person wrote in or was mentioned in. */
        threads(team) {
            const out = [];
            for (const [k, all] of Object.entries(conversations)) {
                if (!k.startsWith(`${team}/`)) continue;
                for (const l of all) {
                    const answers = all.filter((r) => r.parent === l.id);
                    if (answers.length && (l.author === ME || l.mentions.includes(ME) || answers.some((r) => r.author === ME))) out.push({ conversation: k.slice(team.length + 1), root: dressed(all, l), last: dressed(all, answers[answers.length - 1]) });
                }
            }
            return soon(out);
        },
        saved(team) {
            const out = [];
            for (const [k, all] of Object.entries(conversations)) if (k.startsWith(`${team}/`)) for (const l of all) if (saved.has(l.id)) out.push({ conversation: k.slice(team.length + 1), line: dressed(all, l) });
            return soon(out);
        },
        drafts(team) {
            const out = [];
            for (const [k, text] of Object.entries(drafts)) if (k.startsWith(`${team}/`) && text) out.push({ conversation: k.slice(team.length + 1), text });
            return soon(out);
        },
        draft: (team, conversation) => soon(drafts[key(team, conversation)] || ""),
        setDraft(team, conversation, text) {
            if (text) drafts[key(team, conversation)] = text;
            else delete drafts[key(team, conversation)];
            return soon();
        },
        send(team, conversation, message) {
            const all = (conversations[key(team, conversation)] = conversations[key(team, conversation)] || []);
            clock = Math.max(clock + 1000, now());
            all.push(Object.assign(line(ME, 0, message.text), { at: clock, mentions: message.mentions || [], pictures: message.pictures || [], parent: message.parent || null, also: !!message.also }));
            delete drafts[key(team, conversation)];
            tell("changed", { team, conversation });
            return soon();
        },
        edit(team, conversation, lineId, text) {
            const l = (conversations[key(team, conversation)] || []).find((x) => x.id === lineId);
            if (l && l.author === ME) Object.assign(l, { text, edited: true });
            tell("changed", { team, conversation });
            return soon();
        },
        react(team, conversation, lineId, emoji) {
            const l = (conversations[key(team, conversation)] || []).find((x) => x.id === lineId);
            if (l) {
                let r = l.reactions.find((x) => x.emoji === emoji);
                if (!r) l.reactions.push((r = { emoji, by: [] }));
                if (r.by.includes(ME)) r.by = r.by.filter((a) => a !== ME);
                else r.by.push(ME);
                l.reactions = l.reactions.filter((x) => x.by.length);
            }
            tell("changed", { team, conversation });
            return soon();
        },
        save(team, conversation, lineId, on) {
            if (on) saved.add(lineId);
            else saved.delete(lineId);
            tell("changed", { team, conversation });
            return soon();
        },
        createTeam(name) {
            const t = { id: `t${teams.length + 1}`, name, mine: true, members: [ME], channels: [{ id: "general", name: "general", about: "For the whole team", members: [ME], joined: true }], direct: [] };
            teams.push(t);
            conversations[key(t.id, "general")] = [];
            tell("teams");
            return soon(t.id);
        },
        history(team, conversation) {
            const changes = limits[key(team, conversation)] || [];
            const line = cutoffOf(team, conversation);
            const mine = (conversations[key(team, conversation)] || []).filter((l) => l.author === ME);
            const managers = managersOf(team, conversation);
            return soon({ days: changes.length ? changes[changes.length - 1][1] : 0, managers, mayChange: managers.includes(ME), usedBytes: mine.reduce((sum, l) => sum + 120 + l.text.length, 0), pastLimit: mine.filter((l) => l.at < line).length });
        },
        setHistory(team, conversation, days) {
            if (!managersOf(team, conversation).includes(ME)) return Promise.reject(new Error(`only ${managersOf(team, conversation).join(" and ")} can change how long messages are kept here`));
            (limits[key(team, conversation)] = limits[key(team, conversation)] || []).push([(clock = Math.max(clock + 1000, now())), days, ME]);
            tell("changed", { team, conversation });
            return soon(days ? `Messages older than ${days} ${days === 1 ? "day" : "days"} are removed` : "Messages are kept forever from now on");
        },
        freeSpace(team, conversation) {
            const line = cutoffOf(team, conversation);
            const all = conversations[key(team, conversation)] || [];
            const gone = all.filter((l) => l.author === ME && l.at < line);
            conversations[key(team, conversation)] = all.filter((l) => !gone.includes(l));
            return soon(gone.length ? `Freed about ${Math.ceil(gone.reduce((sum, l) => sum + 120 + l.text.length, 0) / 1024)} KB of your storage` : "Nothing of yours here is past the limit");
        },
        createChannel(team, name, about, days) {
            makers[key(team, name)] = ME;
            if (days) limits[key(team, name)] = [[(clock = Math.max(clock + 1000, now())), days, ME]];
            const t = teamOf(team);
            const channel = { id: name, name, about, members: [ME], joined: true };
            t.channels.push(channel);
            conversations[key(team, name)] = [];
            tell("teams");
            return soon(channel.id);
        },
        /** Asks an account to join the team. The answer is a sentence for the person. */
        invite(team, account) {
            const t = teamOf(team);
            if (!/^[a-z][a-z0-9-]{0,23}$/.test(account)) return Promise.reject(new Error(`"${account}" is not an account name`));
            if (t.members.includes(account)) return Promise.reject(new Error(`${account} is already on the team`));
            people[account] = people[account] || { account, name: account, here: false };
            t.members.push(account);
            tell("teams");
            return soon(`${account} was invited to ${t.name}`);
        },
        /** Looks for an invitation from `inviter` and joins the team it names. */
        join(inviter) {
            if (inviter !== "aiko") return Promise.reject(new Error(`${inviter} has no new invitation for you`));
            const t = { id: `t${teams.length + 1}`, name: "Reading Group", mine: false, members: [ME, "aiko"], channels: [{ id: "general", name: "general", about: "For the whole team", members: [ME, "aiko"], joined: true }], direct: ["aiko"] };
            teams.push(t);
            conversations[key(t.id, "general")] = [line("aiko", 30 * MIN, "Glad you joined.")];
            tell("teams");
            return soon(t.id);
        },
        openDirect(team, account) {
            const t = teamOf(team);
            if (!t.direct.includes(account)) t.direct.push(account);
            conversations[key(team, `@${account}`)] = conversations[key(team, `@${account}`)] || [];
            tell("teams");
            return soon(`@${account}`);
        },
    };
})();
