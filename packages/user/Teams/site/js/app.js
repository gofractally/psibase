// THE PAGE. It draws what the data layer (`window.TeamsData`) answers and
// tells it what the person did; it keeps nothing of its own but what is on
// screen (which team, which conversation, which thread is open).
//
// Text a person wrote is only ever put into the page as text
// (`textContent`): nothing here makes HTML from it.
(function () {
    "use strict";
    const data = window.TeamsData;
    const root = document.getElementById("app");
    const EMOJI = ["👍", "🎉", "❤️", "😂", "👀", "🙏", "✅", "🚀", "🤔", "👋", "🔥", "💯", "😅", "😮", "😢", "☕", "📌", "⭐"];

    // ---- small tools ----
    const h = (tag, attrs, ...children) => {
        const node = document.createElement(tag);
        for (const [name, value] of Object.entries(attrs || {})) {
            if (value === false || value == null) continue;
            if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
            else if (name === "class") node.className = value;
            else node.setAttribute(name, value === true ? "" : value);
        }
        for (const child of children.flat()) if (child != null && child !== false) node.append(child);
        return node;
    };
    const ICONS = {
        threads: "M5 6h14v9H10l-4 3v-3H5z",
        drafts: "M5 19l1-4L16 5l3 3L9 18zM14 7l3 3",
        saved: "M7 4h10v16l-5-4-5 4z",
        plus: "M12 5v14M5 12h14",
        back: "M15 5l-7 7 7 7",
        close: "M6 6l12 12M18 6L6 18",
        people: "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM3 19c0-3 3-5 6-5s6 2 6 5M17 11a2.5 2.5 0 1 0 0-5M17 14c2 0 4 2 4 5",
        smile: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM8.5 14c1 1.5 2.2 2 3.5 2s2.500-.5 3.500-2M9 10h.01M15 10h.01",
        picture: "M4 6h16v12H4zM4 15l4-4 4 4 3-3 5 5M15 9.500h.01",
        at: "M16 12a4 4 0 1 0-1.200 2.800c.700 1.200 4.200 1.200 4.200-2.800a7 7 0 1 0-3 5.700",
        send: "M4 12l16-8-6 16-3-6z",
        reply: "M5 6h14v9H10l-4 3v-3H5z",
        edit: "M5 19l1-4L16 5l3 3L9 18z",
        home: "M4 11l8-7 8 7v9h-5v-6H9v6H4z",
        chevron: "M7 10l5 5 5-5",
    };
    const icon = (name) => {
        const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        svg.setAttribute("viewBox", "0 0 24 24");
        svg.setAttribute("class", "icon");
        svg.setAttribute("aria-hidden", "true");
        const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
        path.setAttribute("d", ICONS[name]);
        svg.append(path);
        return svg;
    };
    const hue = (text) => [...text].reduce((sum, c) => (sum * 31 + c.charCodeAt(0)) % 360, 7);
    const initials = (name) =>
        name
            .split(/\s+/)
            .filter(Boolean)
            .slice(0, 2)
            .map((word) => word[0].toUpperCase())
            .join("");
    const avatar = (person, size) => h("span", { class: `avatar ${size || ""}`, style: null, "data-hue": String(Math.floor(hue(person.account) / 30)), "aria-hidden": "true" }, initials(person.name));
    // Who is here: a dot. Where that is not known (null), nothing is drawn rather than "away".
    const dot = (here) => (here == null ? null : h("span", { class: `dot ${here ? "here" : "away"}`, title: here ? "Here now" : "Away" }));
    const presence = (here) => (here == null ? "" : here ? "Here now" : "Away");
    // Something the person did that the data layer refused: said in words, never thrown away.
    const said = (promise) => Promise.resolve(promise).catch((error) => notice(error.message, error.detail));
    // What is said of a time (js/rows.js): a time is its writer's word, and one that is no date is said as no time.
    const rows = window.TeamsRows;
    // A ROW THAT CANNOT BE DRAWN SAYS SO IN ITS PLACE, and everything around it is drawn (js/rows.js `row`).
    // `what`: the row (a word of `rows.UNSHOWN`); `instead`: the plain row, given the words. What the machinery
    // said is kept where a refusal's is, under the notice's Details, and written to the console: each once,
    // however often the row is drawn again.
    const told = new Set();
    const drawnOr = (what, instead, draw) =>
        rows.row(
            draw,
            () => instead(rows.UNSHOWN[what]),
            (error) => {
                const detail = String((error && error.message) || error);
                if (told.has(`${what}: ${detail}`)) return;
                told.add(`${what}: ${detail}`);
                console.error(error);
                notice(rows.UNSHOWN[what], detail);
            },
        );
    const plainLine = (words) => h("p", { class: "event unshown" }, words);

    // ---- what is on screen ----
    const state = {
        me: null,
        teams: [],
        team: null,
        // { kind: "conversation", id } | { kind: "threads" | "drafts" | "saved" }
        view: null,
        lines: [],
        thread: null, // { conversation, root, replies }
        list: [], // what a threads / drafts / saved view lists
        dialog: null,
        notice: "",
    };
    const people = () => (state.team ? state.team.people : []);
    const person = (account) => people().find((p) => p.account === account) || { account, name: account, here: false };
    const conversation = (id) => {
        if (!state.team) return null;
        if (id.startsWith("@")) {
            const p = person(id.slice(1));
            return { id, direct: true, name: p.name, about: presence(p.here), person: p, members: [state.me.account, p.account] };
        }
        const c = state.team.channels.find((x) => x.id === id);
        return c ? Object.assign({ direct: false }, c) : null;
    };
    const label = (c) => (c.direct ? c.name : `# ${c.name}`);
    const pane = (name) => root.setAttribute("data-pane", name);
    // Whether the conversation's own pane is drawn now. A narrow screen draws one pane at a time (style.css): what
    // the page reads behind its lists, or behind a thread, nobody has seen.
    const narrow = window.matchMedia("(max-width: 700px)");
    const drawn = () => !narrow.matches || root.getAttribute("data-pane") === "main";
    // Brings a pane in front by the person's own press (Back, a thread closed), and reads again: where that
    // draws the conversation that is open (on a narrow screen, back from its thread), what arrived behind the
    // thread is seen from here.
    const front = (name) => {
        pane(name);
        changed();
    };

    // ---- a message's text: links and mentions marked, the rest as written ----
    const textOf = (line) => {
        const out = h("span", { class: "text" });
        for (const token of line.text.split(/(\s+)/)) {
            const mention = /^@([a-z][a-z0-9-]*)(.*)$/.exec(token);
            if (mention && line.mentions.includes(mention[1])) {
                out.append(h("span", { class: `mention${mention[1] === state.me.account ? " me" : ""}` }, `@${person(mention[1]).name}`), mention[2]);
                continue;
            }
            let link = null;
            if (token.startsWith("https://")) {
                try {
                    link = new URL(token);
                } catch {
                    link = null;
                }
            }
            if (link && link.protocol === "https:") out.append(h("a", { href: link.href, target: "_blank", rel: "noopener noreferrer" }, token));
            else out.append(token);
        }
        return out;
    };

    const reactions = (line, where) =>
        h(
            "div",
            { class: "reactions" },
            line.reactions.map((r) =>
                h(
                    "button",
                    { class: `reaction${r.by.includes(state.me.account) ? " mine" : ""}`, title: r.by.map((a) => person(a).name).join(", "), onclick: () => said(data.react(state.team.id, where, line.id, r.emoji)) },
                    h("span", { class: "emoji" }, r.emoji),
                    h("span", { class: "count" }, String(r.by.length)),
                ),
            ),
            line.reactions.length ? h("button", { class: "reaction add", "aria-label": "Add a reaction", onclick: (e) => pickEmoji(e.currentTarget, (emoji) => said(data.react(state.team.id, where, line.id, emoji))) }, icon("smile")) : null,
        );

    /** One line. `where`: its conversation. `inThread`: drawn in the thread's panel (no thread summary under it). */
    const drawLine = (line, where, compact, inThread) => {
        const author = person(line.author);
        const actions = h(
            "div",
            { class: "actions" },
            h("button", { "aria-label": "Add a reaction", title: "Add a reaction", onclick: (e) => pickEmoji(e.currentTarget, (emoji) => said(data.react(state.team.id, where, line.id, emoji))) }, icon("smile")),
            !inThread ? h("button", { "aria-label": "Reply in a thread", title: "Reply in a thread", onclick: () => openThread(where, line.parent || line.id) }, icon("reply")) : null,
            h("button", { class: line.saved ? "on" : "", "aria-label": line.saved ? "Remove from saved" : "Save", title: line.saved ? "Remove from saved" : "Save", onclick: () => said(data.save(state.team.id, where, line.id, !line.saved)) }, icon("saved")),
            line.author === state.me.account ? h("button", { "aria-label": "Edit", title: "Edit", onclick: () => editLine(where, line) }, icon("edit")) : null,
        );
        return h(
            "article",
            { class: `line${compact ? " compact" : ""}${line.mentions.includes(state.me.account) ? " to-me" : ""}`, "data-line": line.id, tabindex: "0", onfocus: () => actions.scrollIntoView({ block: "nearest" }) },
            compact ? h("time", { class: "gutter" }, rows.clock(line.at)) : avatar(author),
            h(
                "div",
                { class: "body" },
                !inThread && line.parent ? h("button", { class: "replied", onclick: () => openThread(where, line.parent) }, "replied to a thread: ", h("span", {}, excerpt(where, line.parent))) : null,
                compact ? null : h("header", {}, h("b", {}, author.name), h("time", {}, rows.clock(line.at))),
                h("p", {}, textOf(line), line.edited ? h("span", { class: "edited" }, " (edited)") : null),
                line.pictures.map((p) => h("figure", {}, h("img", { src: p.src, alt: p.name, width: p.width, height: p.height, loading: "lazy" }), h("figcaption", {}, p.name))),
                line.reactions.length ? reactions(line, where) : null,
                !inThread && line.thread
                    ? h(
                          "button",
                          { class: "thread-summary", onclick: () => openThread(where, line.id) },
                          line.thread.people.slice(0, 3).map((a) => avatar(person(a), "tiny")),
                          h("b", {}, `${line.thread.count} ${line.thread.count === 1 ? "reply" : "replies"}`),
                          h("span", {}, rows.ago(line.thread.last, "Last reply ")),
                      )
                    : null,
            ),
            actions,
        );
    };
    const excerpt = (where, rootId) => {
        const first = state.lines.find((l) => l.id === rootId);
        const text = first ? first.text : "an earlier message";
        return text.length > 60 ? `${text.slice(0, 60)}…` : text;
    };

    /** Lines with a rule at each new day; a line right after one of the same author is drawn without the name again. */
    // How long a conversation may keep its messages: days -> the words for it (0: forever).
    const KEEP = { 0: "Forever", 365: "1 year", 90: "90 days", 30: "30 days", 7: "7 days", 1: "1 day" };
    const KEEP_ORDER = [0, 365, 90, 30, 7, 1];
    const keepSelect = (days) => h("select", { name: "keep", "aria-label": "Keep messages for" }, KEEP_ORDER.map((d) => h("option", Object.assign({ value: String(d) }, d === days ? { selected: "" } : {}), KEEP[d])));
    const keepSays = (days) => (days ? `Messages older than ${KEEP[days] || `${days} days`} are removed.` : "Messages are kept forever.");
    const sizeOf = (bytes) => (bytes < 1024 ? `${bytes} bytes` : bytes < 1024 * 1024 ? `${Math.ceil(bytes / 1024)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`);
    const drawLines = (lines, where, inThread) => {
        const out = [];
        let before = null;
        // The day the lines are under (null: none yet). A line whose time is no date has no day line of its own.
        let under = null;
        for (const line of lines) {
            const day = rows.day(line.at);
            if (!inThread && day !== null && day !== under) {
                out.push(h("div", { class: "day", role: "separator" }, h("span", {}, rows.dayLabel(line.at))));
                before = null;
            }
            if (day !== null) under = day;
            if (line.history !== null && line.history !== undefined) {
                // No message: somebody set how long this conversation keeps its messages.
                out.push(drawnOr("message", plainLine, () => h("p", { class: "event", "data-line": line.id }, `${person(line.author).name} set history to ${KEEP[line.history] ? KEEP[line.history].toLowerCase() : `${line.history} days`}`)));
                before = null;
                under = null;
                continue;
            }
            const compact = !!before && before.author === line.author && rows.soon(before.at, line.at) && !line.parent && !before.parent;
            out.push(drawnOr("message", plainLine, () => drawLine(line, where, compact, inThread)));
            before = line;
        }
        return out;
    };

    // A picture as it is sent: no larger than 1280 on its longer side and no more than 400 KB, drawn again by the
    // browser (so nothing but the picture itself is in the file), WebP where the browser makes it, else JPEG.
    const PICTURE_SIDE = 1280;
    const PICTURE_BYTES = 400 * 1024;
    const smaller = async (file) => {
        const bitmap = await createImageBitmap(file);
        const scale = Math.min(1, PICTURE_SIDE / Math.max(bitmap.width, bitmap.height));
        let [width, height] = [Math.max(1, Math.round(bitmap.width * scale)), Math.max(1, Math.round(bitmap.height * scale))];
        for (let attempt = 0; attempt < 8; attempt++) {
            const canvas = document.createElement("canvas");
            [canvas.width, canvas.height] = [width, height];
            canvas.getContext("2d").drawImage(bitmap, 0, 0, width, height);
            for (const type of ["image/webp", "image/jpeg"]) {
                const blob = await new Promise((resolve) => canvas.toBlob(resolve, type, 0.82));
                if (blob && blob.type === type && blob.size <= PICTURE_BYTES) return { name: file.name, mime: type, width, height, blob, src: URL.createObjectURL(blob) };
            }
            [width, height] = [Math.max(1, Math.round(width * 0.75)), Math.max(1, Math.round(height * 0.75))];
        }
        throw new Error("too large");
    };

    // ---- the composer ----
    // A touch screen with nothing that hovers: what is typed comes from a keyboard on the screen.
    const onScreenKeys = () => window.matchMedia("(pointer: coarse) and (hover: none)").matches;
    const composer = (where, options) => {
        const pictures = [];
        const tray = h("div", { class: "tray" });
        const field = h("textarea", { rows: "1", placeholder: options.placeholder, "aria-label": options.placeholder, enterkeyhint: onScreenKeys() ? "enter" : "send" });
        const popup = h("ul", { class: "mentions", role: "listbox", hidden: true });
        const also = options.also ? h("input", { type: "checkbox", id: "also" }) : null;
        const drawTray = () =>
            tray.replaceChildren(
                ...pictures.map((p, i) =>
                    h("span", { class: "chip" }, h("img", { src: p.src, alt: "" }), p.name, h("button", { "aria-label": `Remove ${p.name}`, onclick: () => (pictures.splice(i, 1), drawTray()) }, icon("close"))),
                ),
            );
        const grow = () => {
            field.style.height = "auto";
            field.style.height = `${Math.min(field.scrollHeight, 200)}px`;
        };
        // The word being typed, if it begins with @.
        const typed = () => /(^|\s)@([a-z0-9-]*)$/.exec(field.value.slice(0, field.selectionStart));
        const choose = (account) => {
            const found = typed();
            if (!found) return;
            const start = field.selectionStart - found[2].length;
            field.value = `${field.value.slice(0, start)}${account} ${field.value.slice(field.selectionStart)}`;
            popup.hidden = true;
            field.focus();
        };
        const suggest = () => {
            const found = typed();
            const who = found ? people().filter((p) => p.account !== state.me.account && (p.account.startsWith(found[2]) || p.name.toLowerCase().startsWith(found[2]))) : [];
            popup.hidden = !who.length;
            popup.replaceChildren(...who.slice(0, 6).map((p, i) => h("li", { role: "option", class: i === 0 ? "first" : "", "data-account": p.account, onmousedown: (e) => (e.preventDefault(), choose(p.account)) }, avatar(p, "tiny"), h("b", {}, p.name), h("span", {}, `@${p.account}`), dot(p.here))));
        };
        const send = async () => {
            const text = field.value.trim();
            if (!text && !pictures.length) return;
            const accounts = people().map((p) => p.account);
            const mentions = [...new Set((text.match(/(^|\s)@[a-z][a-z0-9-]*/g) || []).map((m) => m.trim().slice(1)).filter((a) => accounts.includes(a)))];
            const sending = pictures.slice();
            try {
                await data.send(state.team.id, where, { text, mentions, pictures: sending, parent: options.parent || null, also: !!(also && also.checked) });
            } catch (error) {
                return notice(error.message, error.detail);
            }
            pictures.splice(0, sending.length);
            if (field.value.trim() === text) field.value = "";
            // ("Also send to the channel" is asked of each answer anew.)
            if (also) also.checked = false;
            drawTray();
            grow();
        };
        field.addEventListener("input", () => (grow(), suggest(), options.parent || data.setDraft(state.team.id, where, field.value)));
        field.addEventListener("keydown", (e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
                const first = popup.hidden ? null : popup.querySelector("li");
                // (On a phone's keyboard Return is a new line, as in every messenger there: the arrow sends.)
                if (!first && onScreenKeys()) return;
                e.preventDefault();
                if (first) choose(first.getAttribute("data-account"));
                else send();
            } else if (e.key === "Escape") popup.hidden = true;
        });
        // (Safari gives a ticked box and a pressed button no focus: the person goes on typing, and Enter sends, only
        // if the field is given it back.)
        if (also) also.addEventListener("change", () => field.focus());
        const file = h("input", { type: "file", accept: "image/png,image/jpeg,image/webp", hidden: true, multiple: true });
        file.addEventListener("change", async () => {
            const chosen = [...file.files];
            file.value = "";
            for (const f of chosen) {
                try {
                    pictures.push(await smaller(f));
                } catch {
                    notice(`${f.name} is not a picture that can be sent`);
                }
            }
            drawTray();
            field.focus();
        });
        // (What was typed and not sent comes back into an empty box only: never over what the person is typing now.)
        if (!options.parent) data.draft(state.team.id, where).then((text) => field.value || ((field.value = text), grow()));
        return h(
            "form",
            { class: "composer", onsubmit: (e) => (e.preventDefault(), send()) },
            popup,
            h(
                "div",
                { class: "box" },
                field,
                tray,
                h(
                    "div",
                    { class: "tools" },
                    file,
                    h("button", { type: "button", "aria-label": "Add a picture", title: "Add a picture", onclick: () => file.click() }, icon("picture")),
                    h("button", { type: "button", "aria-label": "Add an emoji", title: "Add an emoji", onclick: (e) => pickEmoji(e.currentTarget, (emoji) => ((field.value += emoji), field.focus())) }, icon("smile")),
                    h("button", { type: "button", "aria-label": "Mention a teammate", title: "Mention a teammate", onclick: () => ((field.value += (field.value && !/\s$/.test(field.value) ? " " : "") + "@"), field.focus(), (field.selectionStart = field.value.length), suggest()) }, icon("at")),
                    also ? h("label", { class: "also", for: "also" }, also, `Also send to ${options.also}`) : h("span", { class: "grow" }),
                    h("button", { type: "submit", class: "send", "aria-label": "Send", title: "Send" }, icon("send")),
                ),
            ),
        );
    };

    // ---- small windows ----
    let popover = null;
    const closePopover = () => (popover && popover.remove(), (popover = null));
    const pickEmoji = (anchor, chosen) => {
        closePopover();
        popover = h("div", { class: "emoji-picker", role: "dialog", "aria-label": "Choose an emoji" }, EMOJI.map((emoji) => h("button", { type: "button", onclick: () => (closePopover(), chosen(emoji)) }, emoji)));
        document.body.append(popover);
        const at = anchor.getBoundingClientRect();
        const box = popover.getBoundingClientRect();
        popover.style.left = `${Math.max(8, Math.min(at.left, window.innerWidth - box.width - 8))}px`;
        popover.style.top = `${at.top - box.height - 6 > 8 ? at.top - box.height - 6 : at.bottom + 6}px`;
    };
    document.addEventListener("mousedown", (e) => popover && !popover.contains(e.target) && closePopover());

    const dialog = (title, body, done) => {
        const close = () => ((state.dialog = null), sheet.remove());
        const sheet = h(
            "div",
            { class: "sheet", role: "dialog", "aria-modal": "true", "aria-label": title, onmousedown: (e) => e.target === sheet && close() },
            h("div", { class: "card" }, h("header", {}, h("h2", {}, title), h("button", { class: "plain", "aria-label": "Close", onclick: close }, icon("close"))), body(close), done ? done(close) : null),
        );
        state.dialog = title;
        document.body.append(sheet);
        const first = sheet.querySelector("input, textarea");
        if (first) first.focus();
        return close;
    };
    const formDialog = (title, fields, button, submit) =>
        dialog(title, (close) => {
            const problem = h("p", { class: "problem", role: "alert" });
            const form = h(
                "form",
                {
                    onsubmit: async (e) => {
                        e.preventDefault();
                        try {
                            await submit(Object.fromEntries(new FormData(form)), close, form);
                        } catch (error) {
                            problem.replaceChildren(...wordsOf(error));
                        }
                    },
                },
                fields,
                problem,
                h("footer", {}, h("button", { type: "button", class: "quiet", onclick: close }, "Cancel"), h("button", { type: "submit", class: "primary" }, button)),
            );
            return form;
        });
    // A field whose value has a form (`convert`: js/typed.js) shows it in that form as the person types: nobody is
    // asked to fix capitals or spaces.
    const typed = window.TeamsTyped;
    const fieldOf = (name, text, attrs, hint, convert) => {
        // (`name` is the form's own word for the value, never one a password manager reads as a sign-in's: "team", "channel", "about".)
        const input = h("input", Object.assign({ name, autocomplete: "off", "data-1p-ignore": "true", "data-lpignore": "true", "data-bwignore": "true", "data-form-type": "other" }, attrs));
        if (convert) typed.attach(input, convert);
        return h("label", { class: "field" }, h("span", {}, text), input, hint ? h("small", {}, hint) : null);
    };
    // A field that takes a teammate's account is nobody's sign-in: what it says to a browser is the network
    // library's (`data.field`: an example for a placeholder, no `name`), so no password manager lays its list
    // of saved accounts over it. Its value is read from the field itself (`accountField.value`).
    const accountField = (which, text) => {
        const input = data.field(h("input", { required: true, class: "person" }), which);
        typed.attach(input, typed.accountName);
        return h("label", { class: "field" }, h("span", {}, text), input);
    };
    const accountIn = (form) => accountTyped(form.querySelector("input.person").value);
    const accountTyped = (text) => {
        const account = typed.done(typed.accountName(text).text);
        if (!account) throw new Error("Type who it is: for example alice");
        return account;
    };

    const createTeam = () => {
        const close = formDialog(
            "Create a team",
            [
                h("p", {}, "A team is a group of people with its own channels. You can invite people once it is made."),
                fieldOf("team", "Team name", { required: true, maxlength: "40", placeholder: "Fractally" }),
                h("button", { type: "button", class: "link", id: "have-invitation", onclick: () => (close(), joinTeam()) }, "Were you invited to a team? Join it"),
            ],
            "Create team",
            async ({ team }, done) => {
                const id = await data.createTeam(team.trim());
                done();
                await refresh();
                await openTeam(id);
            },
        );
    };
    const joinTeam = () =>
        formDialog("Join a team", [h("p", {}, "Type who invited you, as they are known on this network."), accountField("inviter", "Invited by")], "Join", async (_, close, form) => {
            const id = await data.join(accountIn(form));
            close();
            await refresh();
            await openTeam(id);
        });
    const createChannel = () =>
        formDialog(
            "Create a channel",
            [
                fieldOf("channel", "Name", { required: true, placeholder: "design" }, "Names are lower-case, with hyphens for spaces.", typed.channelName),
                fieldOf("about", "What it is for (optional)", { maxlength: "80" }),
                h("details", { class: "more" }, h("summary", {}, "History"), h("label", { class: "field" }, h("span", {}, "Keep messages for"), keepSelect(0), h("small", {}, "Older messages are removed for everyone. You can change this later."))),
            ],
            "Create channel",
            async ({ channel: asTyped, about, keep }, close) => {
                const name = typed.done(typed.channelName(asTyped).text);
                if (!name) throw new Error("Give the channel a name");
                if (state.team.channels.some((c) => c.name === name)) throw new Error(`There is a channel named ${name} already`);
                const id = await data.createChannel(state.team.id, name, about, Number(keep) || 0);
                close();
                await openConversation(id);
            },
        );
    const invitePeople = () =>
        formDialog(`Invite people to ${state.team.name}`, [h("p", {}, "They get an invitation the next time they open Teams. Only people on the team can read its channels."), accountField("invitee", "Invite")], "Send invitation", async (_, close, form) => {
            const said = await data.invite(state.team.id, accountIn(form));
            close();
            notice(said);
        });
    // How long the conversation keeps its messages, in its details: said to everyone, changed by those who may.
    // Making it shorter removes messages for good, so that is asked once more before it is done.
    const historyOf = (c, close) => {
        const box = h("section", { class: "history" }, h("h3", {}, "History"), h("p", { class: "says" }, "…"));
        // (What is not there is left out: `replaceChildren` would write the word "null" for it.)
        const show = (...children) => box.replaceChildren(h("h3", {}, "History"), ...children.filter(Boolean));
        const done = async (promise) => {
            try {
                const sentence = await promise;
                close();
                notice(sentence);
                await refresh();
            } catch (error) {
                show(h("p", { class: "problem", role: "alert" }, ...wordsOf(error)));
            }
        };
        const draw = (now) => {
            const names = now.managers.map((a) => person(a).name).join(" and ");
            const select = now.mayChange ? keepSelect(now.days) : null;
            if (select)
                select.onchange = () => {
                    const days = Number(select.value);
                    const shorter = days !== 0 && (now.days === 0 || days < now.days);
                    if (!shorter) return done(data.setHistory(state.team.id, c.id, days));
                    show(
                        h("p", { class: "warning", role: "alert" }, `Messages older than ${KEEP[days]} will be removed for everyone. This cannot be undone.`),
                        h("footer", {}, h("button", { type: "button", class: "quiet", onclick: () => draw(now) }, "Cancel"), h("button", { type: "button", class: "primary danger", id: "remove-older", onclick: () => done(data.setHistory(state.team.id, c.id, days)) }, "Remove older messages")),
                    );
                };
            show(
                h("p", { class: "says" }, keepSays(now.days)),
                select ? h("label", { class: "field" }, h("span", {}, "Keep messages for"), select, h("small", {}, "A longer time does not bring back messages that were already removed.")) : h("small", {}, `${names || "Whoever made this channel"} can change this.`),
                h("p", { class: "storage" }, `Your messages here use about ${sizeOf(now.usedBytes)} of your storage${now.usedBytes ? " (pictures not counted)" : ""}.`),
                now.pastLimit ? h("button", { type: "button", class: "quiet", id: "free-space", onclick: () => done(data.freeSpace(state.team.id, c.id)) }, `Free up space: ${now.pastLimit} ${now.pastLimit === 1 ? "message" : "messages"} past the limit`) : null,
            );
        };
        data.history(state.team.id, c.id).then(draw, (error) => show(h("p", { class: "problem" }, ...wordsOf(error))));
        return box;
    };
    const details = (c) =>
        dialog(label(c), (close) =>
            h(
                "div",
                { class: "details" },
                c.about ? h("p", {}, c.about) : null,
                h("h3", {}, `${c.members.length} ${c.members.length === 1 ? "member" : "members"}`),
                h("ul", { class: "members" }, c.members.map((a) => person(a)).map((p) => h("li", {}, avatar(p, "small"), h("b", {}, p.name), h("span", {}, `@${p.account}`), dot(p.here), h("span", { class: "presence" }, presence(p.here))))),
                historyOf(c, close),
                h(
                    "details",
                    {},
                    h("summary", {}, "Details"),
                    h("p", {}, "Messages here are kept in each member's own files, locked with a key that only the members of this team hold."),
                    h("p", {}, "A dot beside a name says the person has Teams open now. It is shown for teammates who have you in their contacts; of anybody else nothing is known."),
                    h("p", {}, "When messages are kept for a limited time, older ones stop being shown to everyone at once. Each person's own copies are taken out of their own files the next time they write in this team, or when they press \"Free up space\". Nobody can delete another member's files: a teammate who does not open Teams keeps their old messages stored, hidden from everyone and still using their storage, until they open it again."),
                ),
            ),
        );
    const editLine = (where, line) =>
        dialog("Edit message", (close) => {
            const field = h("textarea", { rows: "4" }, line.text);
            return h("form", { onsubmit: async (e) => (e.preventDefault(), await data.edit(state.team.id, where, line.id, field.value.trim()), close()) }, field, h("footer", {}, h("button", { type: "button", class: "quiet", onclick: close }, "Cancel"), h("button", { type: "submit", class: "primary" }, "Save")));
        });
    // What a refusal says: its sentence, and what lies behind it (the words of the machinery) only under "Details".
    const wordsOf = (error) => [error.message, error.detail ? h("details", { class: "behind" }, h("summary", {}, "Details"), h("p", {}, error.detail)) : null].filter(Boolean);
    const notice = (text, detail) => {
        state.notice = text;
        state.noticeDetail = detail || "";
        drawNotice();
        // (One with Details stays long enough to open them.)
        setTimeout(() => state.notice === text && ((state.notice = ""), drawNotice()), detail ? 20000 : 5000);
    };
    const drawNotice = () => {
        const old = document.getElementById("notice");
        if (old) old.remove();
        if (state.notice) document.body.append(h("div", { id: "notice", role: "status" }, ...wordsOf({ message: state.notice, detail: state.noticeDetail })));
    };

    // ---- the panes ----
    const rail = () =>
        h(
            "nav",
            { class: "rail", "aria-label": "Your teams" },
            state.teams.map((t) =>
                drawnOr(
                    "team",
                    (words) => h("button", { class: "team unshown", title: words, "aria-label": words, disabled: true }, "?"),
                    () => h("button", { class: `team${state.team && t.id === state.team.id ? " current" : ""}`, title: t.name, "aria-label": t.name, "data-team": t.id, onclick: () => openTeam(t.id) }, initials(t.name)),
                ),
            ),
            h("button", { class: "team new", title: "Create a team", "aria-label": "Create a team", onclick: createTeam }, icon("plus")),
        );
    const row = (attrs, ...children) => h("li", {}, h("button", attrs, ...children));
    const plainRow = (words) => row({ class: "unshown", disabled: true }, h("span", { class: "name" }, words));
    const isView = (kind, id) => state.view && state.view.kind === kind && (id === undefined || state.view.id === id);
    const side = () => {
        const t = state.team;
        return h(
            "aside",
            { class: "side" },
            h("header", {}, h("h1", {}, t.name), h("button", { class: "plain", "aria-label": "Invite people", title: "Invite people", onclick: invitePeople }, icon("people"))),
            data.sample ? h("p", { class: "sample" }, "Sample team. Nothing here is sent.") : null,
            h(
                "div",
                { class: "scroll" },
                h(
                    "ul",
                    { class: "nav" },
                    row({ class: isView("threads") ? "current" : "", onclick: () => openList("threads") }, icon("threads"), "Threads"),
                    row({ class: isView("drafts") ? "current" : "", onclick: () => openList("drafts") }, icon("drafts"), "Drafts & sent"),
                    row({ class: isView("saved") ? "current" : "", onclick: () => openList("saved") }, icon("saved"), "Saved"),
                ),
                h("h2", {}, "Channels"),
                h(
                    "ul",
                    { class: "channels" },
                    t.channels.map((c) => drawnOr("channel", plainRow, () => row({ class: `${isView("conversation", c.id) ? "current" : ""}${c.unread ? " unread" : ""}`, "data-conversation": c.id, onclick: () => openConversation(c.id) }, h("span", { class: "hash" }, "#"), h("span", { class: "name" }, c.name), c.draft ? icon("drafts") : null, c.unread ? h("span", { class: "badge" }, String(c.unread)) : null))),
                    row({ class: "add", onclick: createChannel }, h("span", { class: "hash" }, icon("plus")), "Add channels"),
                ),
                h("h2", {}, "Direct messages"),
                h(
                    "ul",
                    { class: "direct" },
                    t.direct.map((d) => drawnOr("person", plainRow, () => row({ class: `${isView("conversation", d.id) ? "current" : ""}${d.unread ? " unread" : ""}`, "data-conversation": d.id, onclick: () => openConversation(d.id) }, h("span", { class: "who" }, avatar(d, "small"), dot(d.here)), h("span", { class: "name" }, d.name), d.unread ? h("span", { class: "badge" }, String(d.unread)) : null))),
                    row({ class: "add", onclick: invitePeople }, h("span", { class: "hash" }, icon("plus")), "Invite people"),
                ),
            ),
            h(
                "nav",
                { class: "tabs", "aria-label": "Sections" },
                h("button", { class: "current", onclick: () => pane("side") }, icon("home"), h("span", {}, "Home")),
                h("button", { onclick: () => openList("threads") }, icon("threads"), h("span", {}, "Threads")),
                h("button", { onclick: () => openList("drafts") }, icon("drafts"), h("span", {}, "Drafts")),
                h("button", { onclick: () => openList("saved") }, icon("saved"), h("span", {}, "Saved")),
            ),
        );
    };
    const back = (to) => h("button", { class: "plain back", "aria-label": "Back", onclick: () => front(to) }, icon("back"));
    // A BOX THE PERSON TYPES IN IS MADE ONCE AND STAYS. The lists and the lines are drawn again whenever something
    // arrives (a teammate's message, who is here); the box a person is typing in is not: its words, its caret, its
    // focus, the pictures waiting in it and its list of names stay as they are. A pane that is drawn again for the
    // conversation it already shows gets an empty stand-in where its box is, and `draw` keeps the one on the page.
    const boxFor = (key, where, options) => {
        const there = [...root.querySelectorAll("form.composer")].some((form) => form.getAttribute("data-key") === key);
        const box = there ? h("form", { class: "composer" }) : composer(where, options);
        box.setAttribute("data-key", key);
        return box;
    };
    // At the newest line, the person follows what arrives, and stays there when the box below grows or the
    // on-screen keyboard takes room; once they scroll up to read, they stay where they are.
    const following = (lines) => {
        // (Whether the person scrolled up is read from where the list is, not from scroll events, which a browser
        // sends when it pleases: they are reading further up if the list is away from its end AND not where this
        // page last put it.)
        lines.newest = () => ((lines.scrollTop = lines.scrollHeight), (lines.put = lines.scrollTop));
        lines.readingUp = () => lines.scrollHeight - lines.scrollTop - lines.clientHeight >= 60 && lines.scrollTop !== lines.put;
        const follow = () => lines.readingUp() || lines.newest();
        queueMicrotask(lines.newest);
        if (window.ResizeObserver) new ResizeObserver(follow).observe(lines);
        // (A picture takes its room when it has loaded, which is after its line was drawn.)
        lines.addEventListener("load", follow, true);
        return lines;
    };
    const main = () => {
        if (!state.view) return h("main", { class: "main" });
        if (state.view.kind !== "conversation") return listView();
        const c = conversation(state.view.id);
        // No such conversation, and none to show in its place (`refresh` goes to the team's first one): the pane
        // says so, and has the way back.
        if (!c) return h("main", { class: "main" }, h("header", {}, back("side")), h("p", { class: "empty" }, "No channels yet."));
        const lines = h("div", { class: "lines", role: "log", "aria-label": `Messages in ${label(c)}` }, state.lines.length ? drawLines(state.lines, c.id, false) : h("p", { class: "empty" }, c.direct ? `This is the start of your messages with ${c.name}.` : `This is the start of # ${c.name}.`));
        following(lines);
        const key = `${state.team.id}/${c.id}`;
        return h(
            "main",
            { class: "main", "data-key": key },
            h(
                "header",
                {},
                back("side"),
                c.direct ? h("span", { class: "who" }, avatar(c.person, "small"), dot(c.person.here)) : null,
                h("div", { class: "title" }, h("h2", {}, label(c)), c.about ? h("small", {}, c.about) : null),
                h("button", { class: "plain members", "aria-label": "Members and details", title: "Members and details", onclick: () => details(c) }, icon("people"), h("span", {}, String(c.members.length))),
            ),
            lines,
            boxFor(key, c.id, { placeholder: `Message ${label(c)}` }),
        );
    };
    const LISTS = { threads: ["Threads", "No threads yet. Answer a message to start one."], drafts: ["Drafts & sent", "Nothing waiting to be sent."], saved: ["Saved", "Nothing saved. Save a message to find it here."] };
    const listView = () => {
        const [title, none] = LISTS[state.view.kind];
        const item = (entry) => {
            const c = conversation(entry.conversation);
            const open = entry.root ? () => openConversation(entry.conversation).then(() => openThread(entry.conversation, entry.root.id)) : () => openConversation(entry.conversation);
            const shown = entry.root || entry.line;
            return h(
                "li",
                {},
                h(
                    "button",
                    { class: "entry", onclick: open },
                    h("small", {}, c ? label(c) : `# ${entry.conversation}`),
                    shown ? h("span", { class: "first" }, h("b", {}, person(shown.author).name), " ", shown.text) : h("span", { class: "first" }, entry.text),
                    entry.last ? h("span", { class: "last" }, h("b", {}, person(entry.last.author).name), " ", entry.last.text, h("time", {}, rows.ago(entry.last.at, " · "))) : null,
                ),
            );
        };
        const what = { threads: "thread", drafts: "draft", saved: "message" }[state.view.kind];
        return h("main", { class: "main list" }, h("header", {}, back("side"), h("div", { class: "title" }, h("h2", {}, title))), state.list.length ? h("ul", { class: "entries" }, state.list.map((entry) => drawnOr(what, (words) => h("li", {}, plainLine(words)), () => item(entry)))) : h("p", { class: "empty" }, none));
    };
    const threadPane = () => {
        if (!state.thread) return null;
        const c = conversation(state.thread.conversation);
        const count = state.thread.replies.length;
        const lines = h("div", { class: "lines" }, drawnOr("message", plainLine, () => drawLine(state.thread.root, c.id, false, true)), h("div", { class: "day", role: "separator" }, h("span", {}, `${count} ${count === 1 ? "reply" : "replies"}`)), drawLines(state.thread.replies, c.id, true));
        following(lines);
        const key = `${state.team.id}/${c.id}/${state.thread.root.id}`;
        return h(
            "aside",
            { class: "thread", "aria-label": "Thread", "data-key": key },
            h("header", {}, back("main"), h("div", { class: "title" }, h("h2", {}, "Thread"), h("small", {}, label(c))), h("button", { class: "plain close", "aria-label": "Close thread", onclick: closeThread }, icon("close"))),
            lines,
            boxFor(key, c.id, { placeholder: "Reply…", parent: state.thread.root.id, also: label(c) }),
        );
    };
    const draw = () => {
        root.removeAttribute("aria-busy");
        root.classList.toggle("with-thread", !!state.thread);
        const next = [rail(), state.team ? side() : h("aside", { class: "side" }), main(), threadPane()];
        const old = [...root.children];
        if (old.length < 3) return root.replaceChildren(...next.filter(Boolean));
        put(old[0], next[0]);
        put(old[1], next[1]);
        put(old[2], next[2]);
        if (old[3] && next[3]) put(old[3], next[3]);
        else if (old[3]) old[3].remove();
        else if (next[3]) root.append(next[3]);
    };
    // Puts what was just built where the old one is, changing as little as there is to change: nothing where they
    // are the same; a pane that shows the same conversation keeps its box and gets a new title and new lines; a
    // list keeps how far the person scrolled it.
    const put = (old, next) => {
        if (old.outerHTML === next.outerHTML) return;
        const key = old.getAttribute("data-key");
        if (key && key === next.getAttribute("data-key") && old.children.length === 3 && next.children.length === 3) {
            if (old.children[0].outerHTML !== next.children[0].outerHTML) old.children[0].replaceWith(next.children[0]);
            const [lines, fresh] = [old.children[1], next.querySelector(":scope > .lines")];
            if (lines.innerHTML !== fresh.innerHTML) {
                // Line by line: a line that reads the same stays (with the words a person has selected in it, the
                // button they tabbed to, its picture already loaded); only what changed or is new is put in.
                const [up, top] = [lines.readingUp(), lines.scrollTop];
                const [had, now] = [[...lines.children], [...fresh.children]];
                now.forEach((line, i) => (had[i] ? had[i].outerHTML === line.outerHTML || had[i].replaceWith(line) : lines.append(line)));
                had.slice(now.length).forEach((line) => line.remove());
                if (up) lines.scrollTop = top;
                else lines.newest();
            }
            return;
        }
        const scrolled = [".scroll", ".entries"].map((selector) => [selector, old.querySelector(selector)]).filter(([, element]) => element && element.scrollTop > 0).map(([selector, element]) => [selector, element.scrollTop]);
        old.replaceWith(next);
        for (const [selector, top] of scrolled) if (next.querySelector(selector)) next.querySelector(selector).scrollTop = top;
    };

    // ---- what the person does ----
    // Reads again what is on screen. The person may have moved on while an answer was on its way (another team,
    // another conversation): an answer is kept only if it is still the answer to what is shown.
    const refresh = async () => {
        const teams = await data.teams();
        state.teams = teams;
        const team = state.team && state.team.id;
        const view = state.view;
        const thread = state.thread;
        const still = () => state.team && state.team.id === team && state.view === view;
        // The lines first: a conversation that is drawn is seen, which is what clears its count in the lists.
        if (team && view) {
            const answer = view.kind === "conversation" ? await data.lines(team, view.id, drawn()) : await data[view.kind](team);
            if (still()) view.kind === "conversation" ? (state.lines = answer) : (state.list = answer);
        }
        if (team) {
            const answer = await data.team(team);
            if (still()) state.team = answer;
        }
        // A CONVERSATION THAT IS NOT THERE (an address that names one the team has not; a channel whose maker's
        // files could not be read this time): the team's first one is shown in its place. Nothing kept for it on
        // this device (what was typed and not sent) is touched.
        const first = still() && view && view.kind === "conversation" && !conversation(view.id) ? firstOf(state.team) : "";
        if (first) return leaveThread(), openConversation(first, true);
        if (team && thread) {
            const answer = await data.thread(team, thread.conversation, thread.root.id);
            // (A thread goes with its first message: once that is past the conversation's limit, its pane is closed.)
            if (still() && state.thread === thread) answer ? (state.thread = Object.assign({ conversation: thread.conversation }, answer)) : leaveThread();
        }
        draw();
    };
    // A thread's pane closed by no press of the person's (its conversation or its first message is not there any
    // more). A narrow screen draws one pane: where that was the thread's, it is the conversation's now.
    const leaveThread = () => {
        state.thread = null;
        if (root.getAttribute("data-pane") === "thread") pane("main");
    };
    // The conversation a team opens in: general, else its first channel. "": it has none (that can be read now).
    const firstOf = (team) => {
        const first = team && (team.channels.find((c) => c.name === "general") || team.channels[0]);
        return first ? first.id : "";
    };
    // `conversation`: the one the address asks for (js/ways.js `place`); where the team has no such one, and
    // without it, the team opens in its first channel. Nothing else is opened on the way: what is opened is read.
    const openTeam = async (id, conversation) => {
        state.team = await data.team(id);
        state.thread = null;
        state.view = null;
        const first = window.TeamsWays.opens(state.team, conversation);
        const asked = !!conversation && first === conversation;
        await openConversation(first, !asked);
        return asked;
    };
    const openConversation = async (id, quiet) => {
        state.view = { kind: "conversation", id };
        state.thread = null;
        if (!quiet) pane("main");
        await refresh();
    };
    const openList = async (kind) => {
        state.view = { kind };
        state.thread = null;
        pane("main");
        await refresh();
    };
    const openThread = async (where, rootId) => {
        const thread = await data.thread(state.team.id, where, rootId);
        // (What an answer answers is its writer's word: the first message it names may not be there.)
        if (!thread) return notice(rows.UNSHOWN.thread);
        state.thread = Object.assign({ conversation: where }, thread);
        pane("thread");
        draw();
    };
    const closeThread = () => {
        state.thread = null;
        front("main");
        draw();
    };

    // A change the data layer tells of: read again what is on screen. A
    // composer that is being typed in keeps its words (they are the draft).
    let again = null;
    const changed = () => {
        if (again) return;
        again = Promise.resolve().then(async () => {
            again = null;
            const typing = document.activeElement && document.activeElement.tagName === "TEXTAREA" ? { inThread: !!document.activeElement.closest(".thread"), text: document.activeElement.value } : null;
            await refresh();
            if (typing) {
                const field = root.querySelector(`${typing.inThread ? ".thread" : ".main"} textarea`);
                if (field) (field.value = typing.text), field.focus();
            }
        });
    };
    data.on("changed", changed);
    data.on("teams", changed);
    data.on("presence", changed);
    // (Where the person has to decide something in another app first (room in their files, say), Home shows that
    // app's page over this one and the call waits: nothing for this page to draw.)
    document.addEventListener("keydown", (e) => e.key === "Escape" && (closePopover(), state.thread && !state.dialog && closeThread()));
    // A press whose reading was refused (a conversation that cannot be opened, say): said in words here, wherever
    // the press was, so that nothing fails silently with the old picture left on screen.
    window.addEventListener("unhandledrejection", (e) => (e.preventDefault(), notice(String((e.reason && e.reason.message) || e.reason), e.reason && e.reason.detail)));

    (async () => {
        // Where the page is: in Home with somebody signed in, or a sentence in place of the app (js/ways.js).
        const at = await data.start();
        if (!at.ask) {
            root.removeAttribute("aria-busy");
            return root.replaceChildren(h("p", { class: "empty", id: "cannot-start" }, ...wordsOf({ message: at.sentence, detail: at.detail })));
        }
        try {
            state.me = await data.session();
            state.teams = await data.teams();
        } catch (error) {
            root.removeAttribute("aria-busy");
            return root.replaceChildren(h("p", { class: "empty", id: "cannot-start" }, ...wordsOf(error)));
        }
        // (The page has started: from here it reads again by itself.) A narrow window made wide draws the
        // conversation beside the lists (a phone turned on its side, say): it is seen from then.
        narrow.addEventListener("change", changed);
        if (!state.teams.length) return draw(), createTeam();
        pane("side");
        // What the address asks for: a conversation's own place, ?team=<id>&open=<conversation> (a notice of the
        // app's icon leads there; js/ways.js `place`). (The mock's pictures use ?open=<conversation> alone.)
        const ask = window.TeamsWays.place(location.search, state.teams);
        if (!(await openTeam(ask.team, ask.open))) pane(window.matchMedia("(max-width: 700px)").matches ? "side" : "main");
    })();
    window.TeamsPage = { state, openConversation, openThread, openList, createTeam, createChannel, invitePeople, joinTeam };
})();
