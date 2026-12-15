// THE DATA LAYER, ANSWERED BY THE APP'S CLIENT PLUGIN. The page (app.js)
// asks the same calls as of data/mock.js; this file turns each into a call
// of the plugin (`clientPlugin()` of the network's page library) and the
// plugin's answers into the shapes the page draws. It holds no key, opens
// no connection and reads no file: the plugin does, through its host.
//
// Kept on this device only, as a convenience: what was typed and not sent,
// and how far each conversation was read.
(function () {
    "use strict";
    // TEAMS IS AN APP OF HOME: it runs in Home's frame and nowhere else. At its own address there is nothing to
    // use: the person is sent to Home with Teams open, at the same place in it. (No call is made, no library read.)
    if (window.top === window) {
        const [app, ...network] = location.host.split(".");
        location.replace(`${location.protocol}//home.${network.join(".")}/@${app}${location.pathname}${location.search}${location.hash}`);
        const waits = () => new Promise(() => {});
        window.TeamsData = new Proxy({}, { get: () => waits });
        return;
    }
    const library = import("/common/common-lib.js");
    const plugin = library.then((lib) => lib.clientPlugin());
    const handlers = {};
    const tell = (name, detail) => (handlers[name] || []).forEach((h) => h(detail || {}));
    let me = null;

    const hexOf = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    const bytesOf = (hex) => Uint8Array.from(hex.match(/../g) || [], (pair) => parseInt(pair, 16));

    /** One call of the plugin. Where the person has to decide something in another app first (room in their
     *  files, whether names may be read), the page is told, with how to go there. */
    const call = async (method, args) => {
        const [lib, p] = await Promise.all([library, plugin]);
        try {
            return await p.call(method, args || {});
        } catch (error) {
            const need = lib.needsUser(error);
            if (need) tell("needs", { sentence: need.sentence, go: () => p.proceed(need) });
            const words = error && error.sentence ? error.sentence : String((error && error.message) || error).replace(/^[a-z-]+: /, "");
            // The person's keys could not be asked of their vault from here (seen in Safari: the vault's frame is
            // kept apart from the page it is in). Said plainly; what the host said is under Details.
            if (/keeps your vault apart|your key in this app cannot be used here/.test(words)) throw Object.assign(new Error("Teams cannot reach your keys in this browser yet."), { detail: words });
            throw new Error(words);
        }
    };

    // Pictures are read once each and kept for the page's life.
    const pictures = new Map();
    const pictureOf = (team, picture) => {
        const key = `${team}/${picture.author}/${picture.file}`;
        if (!pictures.has(key))
            pictures.set(
                key,
                call("picture", { team, author: picture.author, file: picture.file })
                    .then((hex) => (hex ? URL.createObjectURL(new Blob([bytesOf(hex)], { type: picture.mime })) : null))
                    .catch(() => null),
            );
        return pictures.get(key);
    };
    const lineOf = async (team, line) => ({
        id: line.id,
        author: line.author,
        at: Number(line.at_ms),
        text: line.text,
        edited: line.edited,
        mentions: line.mentions,
        reactions: line.reactions,
        pictures: (await Promise.all(line.pictures.map(async (p) => ({ name: p.name, src: await pictureOf(team, p), width: p.width || null, height: p.height || null })))).filter((p) => p.src),
        parent: line.parent || null,
        also: line.also,
        saved: line.saved,
        thread: line.thread_count ? { count: line.thread_count, last: Number(line.thread_last_ms), people: line.thread_people } : null,
        // A number: no message, but `author` setting how many days the conversation keeps its messages (0: forever).
        history: line.history_days === null || line.history_days === undefined ? null : Number(line.history_days),
    });
    const linesOf = (team, lines) => Promise.all(lines.map((line) => lineOf(team, line)));

    const draftKey = (team, conversation) => `teams-draft/${me}/${team}/${conversation}`;
    // How far the person has read each conversation: kept on this device only, like what was typed.
    const readKey = (team, conversation) => `teams-read/${me}/${team}/${conversation}`;
    const unreadOf = async (team, conversation) => {
        const seen = Number(kept(readKey(team, conversation))) || 0;
        const lines = await call("lines", { team, conversation }).catch(() => []);
        return lines.filter((line) => line.author !== me && Number(line.at_ms) > seen).length;
    };
    const kept = (key) => {
        try {
            return localStorage.getItem(key) || "";
        } catch {
            return "";
        }
    };

    // WHO IS HERE NOW, AND TELLING THEM. While the page is open in the dock, the dock passes small notes between
    // this app's open pages. Two things ride on it: whether a teammate's page is open (asked of the dock), and a
    // note with no content, "I wrote something", so that their page reads this person's files at once instead of
    // at its next look. A teammate is known to be here only if they have this person in their contacts (the
    // dock's rule); of anybody else nothing is known, and nothing is drawn: never "away" for somebody who may
    // be sitting there.
    const here = new Set();
    let teammates = [];
    const peer = library.then((lib) => lib.dock.peer);
    const look = async () => {
        const port = await peer;
        await Promise.all(
            teammates.map(async (account) => {
                const is = await port.isPresent(account).catch(() => false);
                if (is === here.has(account)) return;
                if (is) here.add(account);
                else here.delete(account);
                tell("presence", { account, here: is ? true : null });
            }),
        );
    };
    peer.then((port) => {
        port.onMessage(({ from, data }) => void call("heard", { from, bytes: hexOf(data) }).catch(() => undefined));
        // (At the app's own address there is no dock and so nobody to hear: the page works without.)
        port.present().catch(() => undefined);
    });

    plugin.then((p) => {
        p.on("changed", ({ team }) => tell("changed", { team }));
        p.on("teams_changed", () => tell("teams"));
        p.on("tell", ({ to, bytes }) => void peer.then((port) => to.filter((account) => here.has(account)).forEach((account) => void port.send(account, bytesOf(bytes)).catch(() => undefined))));
        p.onSession(() => tell("teams"));
    });
    // What teammates wrote is in their files: looked at again while the page is shown, and who is here with it.
    let shown = null;
    library.then((lib) =>
        lib.dock.every(20_000, () => {
            if (!shown) return;
            void call("refresh", { team: shown }).catch(() => undefined);
            void look();
        }),
    );

    window.TeamsData = {
        sample: false,
        on(name, handler) {
            (handlers[name] = handlers[name] || []).push(handler);
        },
        async session() {
            const session = await call("session");
            me = session.account;
            return session;
        },
        teams: () => call("teams"),
        async team(team) {
            const t = await call("team", { team });
            if (!t) return null;
            shown = team;
            const members = t.people.map((p) => p.account);
            const others = members.filter((account) => account !== me);
            if (others.join() !== teammates.join()) {
                teammates = others;
                void look();
            }
            const hereOf = (account) => (here.has(account) ? true : null);
            const unread = new Map(await Promise.all([...t.channels.map((c) => c.id), ...t.direct.map((account) => `@${account}`)].map(async (id) => [id, await unreadOf(team, id)])));
            const name = (account) => (t.people.find((p) => p.account === account) || { name: account }).name;
            return {
                id: t.id,
                name: t.name,
                // A dot is drawn for a teammate who is known to be here; for nobody else.
                people: t.people.map((p) => ({ account: p.account, name: p.name, here: hereOf(p.account) })),
                channels: t.channels.map((c) => ({ id: c.id, name: c.name, about: c.about, joined: true, members, unread: unread.get(c.id), draft: !!kept(draftKey(team, c.id)) })),
                direct: t.direct.map((account) => ({ id: `@${account}`, account, name: name(account), here: hereOf(account), unread: unread.get(`@${account}`) })),
            };
        },
        async lines(team, conversation) {
            const lines = await call("lines", { team, conversation });
            // (The page asks for the conversation the person is looking at: they have read this far.)
            const newest = lines.reduce((at, line) => Math.max(at, Number(line.at_ms)), 0);
            try {
                if (newest > (Number(kept(readKey(team, conversation))) || 0)) localStorage.setItem(readKey(team, conversation), String(newest));
            } catch {
                /* nothing kept on this device */
            }
            return linesOf(team, lines);
        },
        async thread(team, conversation, root) {
            const t = await call("thread", { team, conversation, root });
            return t ? { root: await lineOf(team, t.root), replies: await linesOf(team, t.replies) } : null;
        },
        threads: async (team) => Promise.all((await call("threads", { team })).map(async (f) => ({ conversation: f.conversation, root: await lineOf(team, f.line), last: f.last ? await lineOf(team, f.last) : null }))),
        saved: async (team) => Promise.all((await call("saved", { team })).map(async (f) => ({ conversation: f.conversation, line: await lineOf(team, f.line) }))),
        async drafts(team) {
            const out = [];
            const prefix = `teams-draft/${me}/${team}/`;
            try {
                for (let i = 0; i < localStorage.length; i++) {
                    const key = localStorage.key(i);
                    if (key.startsWith(prefix) && localStorage.getItem(key)) out.push({ conversation: key.slice(prefix.length), text: localStorage.getItem(key) });
                }
            } catch {
                /* nothing kept on this device */
            }
            return out;
        },
        draft: async (team, conversation) => kept(draftKey(team, conversation)),
        async setDraft(team, conversation, text) {
            try {
                if (text) localStorage.setItem(draftKey(team, conversation), text);
                else localStorage.removeItem(draftKey(team, conversation));
            } catch {
                /* nothing kept on this device */
            }
        },
        async send(team, conversation, message) {
            const pictures = await Promise.all((message.pictures || []).map(async (p) => ({ name: p.name, mime: p.mime, width: p.width || 0, height: p.height || 0, bytes: hexOf(new Uint8Array(await p.blob.arrayBuffer())) })));
            await call("send", { team, conversation, message: { text: message.text, mentions: message.mentions || [], pictures, parent: message.parent || "", also: !!message.also } });
            await this.setDraft(team, conversation, "");
        },
        edit: (team, conversation, line, text) => call("edit", { team, conversation, line, text }),
        react: (team, conversation, line, emoji) => call("react", { team, conversation, line, emoji }),
        save: (team, conversation, line, on) => call("save", { team, line, on }),
        createTeam: (name) => call("create_team", { name }),
        createChannel: (team, name, about, days) => call("create_channel", { team, name, about: about || "", keep_days: days || 0 }),
        /** How long a conversation keeps its messages, who may change it, and what the person's own messages there take. */
        async history(team, conversation) {
            const now = await call("history", { team, conversation });
            return { days: Number(now.days), managers: now.managers, mayChange: now.may_change, usedBytes: Number(now.used_bytes), pastLimit: Number(now.past_limit) };
        },
        setHistory: (team, conversation, days) => call("set_history", { team, conversation, days }),
        freeSpace: (team, conversation) => call("free_space", { team, conversation }),
        invite: (team, account) => call("invite", { team, account }),
        join: (inviter) => call("join", { inviter }),
        openDirect: async (team, account) => `@${account}`,
    };
})();
