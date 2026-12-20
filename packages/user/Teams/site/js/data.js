// THE DATA LAYER, ANSWERED BY THE APP'S CLIENT PLUGIN. The page (app.js)
// asks the same calls as of data/mock.js (the preview's made-up data);
// this file turns each into a call of the plugin (`clientPlugin()` of the
// network's page library, asked through Home's frame) and the plugin's
// answers into the shapes the page draws. It holds no key, opens no
// connection, makes no frame and reads no file: the plugin does, through
// its host.
//
// Kept on this device only, as a convenience: what was typed and not sent.
// HOW FAR THE PERSON HAS READ a conversation is the plugin's to keep, and it
// is kept nowhere else: this file says what the person is looking at
// (`mark_read`) and asks how much waits (`unread`).
import { account, clientPlugin, dock, onlyInHome, quietField } from "/common/common-lib.js";

const ways = window.TeamsWays;
const handlers = {};
const tell = (name, detail) => (handlers[name] || []).forEach((h) => h(detail || {}));
let me = null;

// WHERE THE PAGE IS, AND SO WHAT IT DOES (js/ways.js `where`, which says why). In Home's frame, with somebody
// signed in to Home, the client plugin is asked THROUGH HOME'S FRAME (`clientPlugin()` in the dock posts to the
// dock, which carries to its one supervisor: packages/user/Supervisor/DOCK-APPS.md), as Chat's and Forum's
// pages do. Anywhere else nothing is asked: this page never makes a frame of the supervisor's or the vault's
// (its policy, site-settings/_csp, allows no frame at all).
// At its own address there is nothing to use: the tab goes to Home with Teams open, at the same place in it
// (the library's `onlyInHome`, the one hand-over every app makes).
const top = onlyInHome();
// (In Home the account is Home's: the library's account part tells the dock this page's height, route and title.)
if (!top) void account.ready;
const started = top ? new Promise(() => {}) : dock.ready.then((hello) => ways.where(false, hello));
const plugin = started.then((at) => (at.ask ? clientPlugin() : null));

const hexOf = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const bytesOf = (hex) => Uint8Array.from(hex.match(/../g) || [], (pair) => parseInt(pair, 16));

/** One call of the plugin, through Home's frame. A refusal is a sentence; what the machinery said is under Details (`detail`). */
const call = async (method, args) => {
    const [at, p] = await Promise.all([started, plugin]);
    // (Nothing was asked: Home does not carry for this page. The sentence is `where`'s.)
    if (!p) throw Object.assign(new Error(at.sentence), { detail: at.detail });
    try {
        return await p.call(method, args || {});
    } catch (error) {
        const said = ways.refusal(String((error && error.message) || error));
        throw Object.assign(new Error(said.message), { detail: said.detail });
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
const port = dock.peer;
const look = async () => {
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
// What teammates wrote is in their files: looked at again while the page is shown, and who is here with it.
let shown = null;
// (All of it only where Home carries: otherwise there is no plugin to hear, and nothing is said to the dock.)
plugin.then((p) => {
    if (!p) return;
    port.onMessage(({ from, data }) => void call("heard", { from, bytes: hexOf(data) }).catch(() => undefined));
    port.present().catch(() => undefined);
    p.on("changed", ({ team }) => tell("changed", { team }));
    p.on("teams_changed", () => tell("teams"));
    p.on("tell", ({ to, bytes }) => to.filter((teammate) => here.has(teammate)).forEach((teammate) => void port.send(teammate, bytesOf(bytes)).catch(() => undefined)));
    p.onSession(() => tell("teams"));
    dock.every(20_000, () => {
        if (!shown) return;
        void call("refresh", { team: shown }).catch(() => undefined);
        void look();
    });
    // Shown to the person again (the app came to the front, the tab did): what is on screen is read again,
    // and so said to be seen (`lines`).
    dock.onVisibility((visible) => void (visible && shown && tell("changed", { team: shown })));
});

// NAMES ARE READ AFTER THE PICTURE, NEVER BEFORE IT. A team is drawn from what the plugin holds, with each person
// shown by their account; their names are in Profiles, which asks the person once whether Teams may show names
// and pictures, and the read waits for their answer. So it is asked for only once a team is on screen (the page's
// first picture is drawn: `#app` is no longer busy), nothing waits for it, and when it brings a name the page is
// told to read the team again. Where the person said no, nobody is asked again while the page is open and
// teammates stay shown by their accounts.
let naming = false;
let namesRefused = false;
const drawn = () =>
    new Promise((resolve) => {
        const app = typeof document.getElementById === "function" ? document.getElementById("app") : null;
        if (!app) return resolve();
        // (Two frames on from the one in which the page stopped being busy: that picture has been shown.)
        const look = () => (app.hasAttribute("aria-busy") ? requestAnimationFrame(look) : requestAnimationFrame(() => requestAnimationFrame(resolve)));
        look();
    });
const readNames = (team) => {
    if (naming || namesRefused) return;
    naming = true;
    void drawn()
        .then(() => call("names", { team }))
        .then(
            (changed) => {
                naming = false;
                if (changed) tell("changed", { team });
            },
            () => {
                naming = false;
                namesRefused = true;
            },
        );
};

window.TeamsData = {
    sample: false,
    /** Where the page is (js/ways.js `where`): `{ ask: true }`, or a sentence to show in place of the app. Asked first. */
    start: () => started,
    /** A field that takes a teammate's account (`which`: one of js/ways.js `FIELDS`): what it says to a browser and a password manager is the library's. */
    field: (input, which) => quietField(input, ways.FIELDS[which]),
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
        // (Not waited for: see `readNames`.)
        readNames(team);
        const hereOf = (account) => (here.has(account) ? true : null);
        // How many messages wait in each conversation: the plugin's count (it keeps how far the person read).
        const unread = new Map((await call("unread", { team }).catch(() => [])).map((waiting) => [waiting.conversation, Number(waiting.count)]));
        const name = (account) => (t.people.find((p) => p.account === account) || { name: account }).name;
        return {
            id: t.id,
            name: t.name,
            // A dot is drawn for a teammate who is known to be here; for nobody else.
            people: t.people.map((p) => ({ account: p.account, name: p.name, here: hereOf(p.account) })),
            channels: t.channels.map((c) => ({ id: c.id, name: c.name, about: c.about, joined: true, members, unread: unread.get(c.id) || 0, draft: !!kept(draftKey(team, c.id)) })),
            direct: t.direct.map((account) => ({ id: `@${account}`, account, name: name(account), here: hereOf(account), unread: unread.get(`@${account}`) || 0 })),
        };
    },
    // `seen`: the page draws this conversation for the person now (on a narrow screen its lists, or a thread, can
    // be in front of the one that is open).
    async lines(team, conversation, seen) {
        const lines = await call("lines", { team, conversation });
        // THE PERSON IS LOOKING AT THIS CONVERSATION: the plugin is told how far they have seen it, before the
        // lists are read again (their counts come from it). Only where the page says it is drawn, and only while
        // the page is shown to them: behind another app, or in a tab that is not in front, nobody reads it.
        if (lines.length && seen === true && dock.visible()) await call("mark_read", { team, conversation, line: lines[lines.length - 1].id }).catch(() => undefined);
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
