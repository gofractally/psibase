// PSITUBE'S PAGE. It draws what its hooks answer and tells them what the
// person did; it makes no request of its own.
//
// THE HOOKS (`start(root, hooks)`): what the page stands on. The real ones
// (`real.mjs`) answer from the app's client plugin and the player
// (DESIGN.md, 3); dummy ones answer from memory where the page is worked on.
//   account      the signed-in account's name; "": nobody
//   framed       whether the page is inside the dock (which shows the account in its own bar)
//   canShare     whether this browser can share at all (RTCPeerConnection)
//   openSettings common-lib's; with `seal`, `store` (settings.ts). Nothing is kept in the browser: sharing.mjs.
//   latest()     -> { videos, signIn }   signIn: the node asks for a sign-in before more is answered
//   video(id)    -> a video's record, or null
//   play(video, { sharing }, tell) -> stop()
//                tell({ played, peers }) as segments arrive; tell({ fault }) when it cannot play. `sharing` false: THE PLAYER LOADS NO SHARING
//                CODE AND OPENS NO CONNECTION TO ANYBODY BUT THE HOST.
//   signIn()     the person asked to sign in
//   kept(video)  -> { account, domain, kind } of the host the video is played from, or null (none can be reached). CONTACTS NO HOST.
//                kind: "own" (one of the account's hosts), "producer" (run by a producer of the network), "other"; absent: not known.
//   mayReach(domain) -> true | false | null   whether this app may contact the host for this account, as the dock says
//                NOW; nothing is shown. null: the page is not in the dock, which is where the question lives.
//   askReach(domain) -> true | false   THE DOCK ASKS THE PERSON. Called only inside a press of theirs.
//   myHosts()    -> [{ account, domain }]  the account's own hosts
//   keep(host, bytes)  -> the block's id, as the plugin says it. Stores one block at the account's host `host`
//   write(host, cut)   writes and stores the manifest of a video the page cut: { codecs, width, height, init, segments: [{ cid, duration_ms }] }, ids as `keep` answered them
//   cutter       (only where the page is worked on) { worker, quiet_ms }: another thread in the cutter's place
//   span         THE APP'S SETTING (off): true lets the pictures between two key frames lie in several segments (cut.mjs, `plan`; DESIGN.md 7.5)
//   adopt(host, read)  -> { manifest, duration_ms, width, height, bytes, blocks }  has the host keep what was stored, readable at `read`
//   giveUp(host) forgets what was stored and not adopted
//   publish(video)     the record: { title, manifest, hosts, duration_ms, width, height, bytes, read }
import { mayShare, openPsiTubeSettings, paysLine, sharingState, sourceLine } from "./sharing.mjs";
import { Refusal } from "./cut.mjs";
import { cutFile } from "./cutting.mjs";
import { CUT, MAX_BLOCK, OPT_IN, PUBLISH, REACH, SHARING_NAME, SIGN_IN, SIGN_IN_TO_BROWSE, fromViewers } from "./words.mjs";

/** An element: attributes (`on…`: a listener; `class`), then children (text or elements; null: none). */
/** Puts `children` in `parent` in place of what it holds; what is null, undefined or false is nothing. */
const put = (parent, ...children) => parent.replaceChildren(...children.flat().filter((child) => child !== null && child !== undefined && child !== false));
const h = (tag, attributes = {}, ...children) => {
    const element = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) {
        if (value === null || value === undefined || value === false) continue;
        if (name.startsWith("on")) element.addEventListener(name.slice(2), value);
        // (A custom property, set on the element's own style object: the site's policy allows no style written in markup.)
        else if (name.startsWith("--")) element.style.setProperty(name, String(value));
        else element.setAttribute(name, value === true ? "" : String(value));
    }
    for (const child of children.flat()) if (child !== null && child !== undefined && child !== false) element.append(child);
    return element;
};

const clock = (ms) => {
    const s = Math.floor(ms / 1000);
    const two = (n) => String(n).padStart(2, "0");
    return s >= 3600 ? `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
};

/** The place in the page: "" the latest videos; "v/<id>" a video; "sharing" the setting's own screen; "publish". */
const placeOf = (hash) => {
    const at = hash.replace(/^#\/?/, "");
    if (at === "sharing") return { screen: "sharing" };
    if (at === "publish") return { screen: "publish" };
    const video = /^v\/([1-9][0-9]{0,19})$/.exec(at);
    return video ? { screen: "video", id: video[1] } : { screen: "latest" };
};

export const start = (root, hooks) => {
    const settings = openPsiTubeSettings(hooks);
    // THE SETTINGS ARE READ FROM THE ACCOUNT'S FILES AS THE PAGE LOADS (nothing of them is kept in the browser). The
    // page draws at once with the defaults; only the player waits for the read, so that it is started once, as the
    // person set it, and not first without sharing and then again with it.
    const read = settings.load();
    const state = () => sharingState({ account: hooks.account, canShare: hooks.canShare, values: settings.get() });
    let stop = null; // the player now playing
    let drawn = 0; // which drawing is the current one (an answer for an older one is dropped)
    let notSaved = false;

    const go = (hash) => {
        if (location.hash === hash) draw();
        else location.hash = hash;
    };

    // A letter on a colour of its own: what stands for a video until its thumbnail is had.
    const tile = (video) => h("div", { class: "tile", "--hue": (Number(video.id) * 67) % 360, "aria-hidden": "true" }, h("span", {}, (video.title.trim()[0] ?? "?").toUpperCase()), h("b", {}, clock(video.duration_ms)));

    const signInCard = () => h("section", { class: "card ask" }, h("p", {}, SIGN_IN_TO_BROWSE), h("button", { class: "primary", onclick: () => hooks.signIn() }, SIGN_IN));

    const latest = async (mine) => {
        const body = h("main", { class: "latest" }, h("p", { class: "quiet" }, "Reading…"));
        put(root, header(), body);
        let answer;
        try {
            answer = await hooks.latest();
        } catch (error) {
            if (mine()) put(body, h("p", { class: "fault", role: "alert" }, `The videos could not be read: ${error?.message ?? error}`));
            return;
        }
        if (!mine()) return;
        const list = answer.videos.map((video) =>
            h("a", { class: "video", href: `#/v/${video.id}` }, tile(video), h("div", { class: "about" }, h("strong", {}, video.title), h("span", { class: "quiet" }, video.owner))),
        );
        put(body, 
            list.length ? h("div", { class: "grid" }, list) : !answer.signIn ? h("p", { class: "quiet" }, "No videos yet.") : null,
            // Asked to sign in: said as what to do next, and never as a failure.
            answer.signIn ? signInCard() : null,
        );
    };

    /** The card under a video that says where sharing stands and leads to its screen. */
    const sharingCard = (where) => {
        if (where === "unavailable") return h("p", { class: "quiet" }, OPT_IN.unavailable);
        if (where === "guest") return h("p", { class: "quiet" }, OPT_IN.guest);
        return h(
            "a",
            { class: "card setting", href: "#/sharing" },
            h("span", {}, SHARING_NAME),
            h("b", { class: where === "on" ? "on" : "off" }, where === "on" ? "On" : "Off"),
        );
    };

    /**
     * The card that stands where a host may not be contacted yet. THE QUESTION IS HOME'S, in its own bar, and it is
     * put only by the person's press: `askReach` is called in the button's own listener and nowhere else.
     */
    const reachCard = (domain, then, says = REACH.kept(domain), kind = undefined) => {
        const said = h("p", { class: "quiet", role: "status", hidden: true });
        const button = h("button", { class: "primary", onclick: async () => {
            button.disabled = true;
            let yes = false;
            let why = REACH.no;
            try {
                yes = await hooks.askReach(domain);
            } catch (error) {
                why = error?.reason === "no-dock" ? REACH.no_dock : `${REACH.no} (${error?.message ?? error})`;
            }
            if (yes) return then();
            said.textContent = why;
            said.hidden = false;
            button.disabled = false;
        } }, REACH.allow(domain));
        return h("section", { class: "card reach" }, h("p", {}, says), kind === "other" ? h("p", { class: "warn" }, REACH.other) : null, h("p", {}, REACH.not_yet), h("div", { class: "actions" }, button), said);
    };

    const video = async (id, mine) => {
        const body = h("main", { class: "watch" }, h("p", { class: "quiet" }, "Reading…"));
        put(root, header(), body);
        let record;
        try {
            record = await hooks.video(id);
        } catch (error) {
            if (mine()) put(body, h("p", { class: "fault", role: "alert" }, `The video could not be read: ${error?.message ?? error}`));
            return;
        }
        if (!mine()) return;
        if (!record) {
            put(body, hooks.account ? h("p", { class: "quiet" }, "There is no such video, or it is not yours to watch.") : signInCard());
            return;
        }
        // WHERE IT IS KEPT, AND WHETHER THIS APP MAY CONTACT THAT HOST. Until the dock says yes the player is not
        // started: starting it is what contacts the host.
        let at, may;
        try {
            at = await hooks.kept(record);
            may = at === null ? null : await hooks.mayReach(at.domain);
        } catch (error) {
            if (mine()) put(body, h("p", { class: "fault", role: "alert" }, `The video could not be read: ${error?.message ?? error}`));
            return;
        }
        if (!mine()) return;
        const about = [h("h1", {}, record.title), h("p", { class: "quiet" }, `${record.owner} · ${clock(record.duration_ms)} · ${record.width}×${record.height}`)];
        if (at === null) return put(body, h("div", { class: "player" }, tile(record)), about, h("p", { class: "quiet" }, REACH.nowhere));
        if (may === false) return put(body, h("div", { class: "player" }, tile(record)), about, reachCard(at.domain, draw, REACH.kept(at.domain), at.kind));
        await read;
        if (!mine()) return;
        const where = state();
        const frame = h("div", { class: "player" }, tile(record));
        const line = h("p", { class: "source", "aria-live": "polite", hidden: true });
        const pays = h("p", { class: "pays" }, paysLine(where, null, record, hooks.account));
        const fault = h("p", { class: "fault", role: "alert", hidden: true });
        put(body, 
            frame,
            about,
            fault,
            h("section", { class: "cost" }, line, pays),
            sharingCard(where),
        );
        // ONE PLACE decides whether the player may share: the state, which is "on" only by the person's own setting.
        stop = hooks.play(record, { sharing: mayShare(where), frame }, (counts) => {
            if (!mine()) return;
            if (counts.fault !== undefined) {
                fault.textContent = `The video cannot be played: ${counts.fault}`;
                fault.hidden = false;
                return;
            }
            const text = sourceLine(where, counts);
            line.textContent = text ?? "";
            line.hidden = text === null;
            pays.textContent = paysLine(where, counts, record, hooks.account);
        });
    };

    const sharing = () => {
        const where = state();
        const back = () => history.length > 1 ? history.back() : go("#/");
        const set = async (on) => {
            settings.set({ peer_sharing: on });
            // Said only where there is a file to write and it could not be written now; the choice holds on the device either way.
            notSaved = false;
            if (settings.remote) await settings.flush().catch(() => (notSaved = true));
            draw();
        };
        const lists = [
            h("h2", {}, OPT_IN.does_title),
            h("ul", {}, OPT_IN.does.map((text) => h("li", {}, text))),
            h("h2", {}, OPT_IN.seen_title),
            h("ul", { class: "seen" }, OPT_IN.seen.map((text) => h("li", {}, text))),
            h("p", {}, OPT_IN.checked),
            h("p", {}, OPT_IN.example_title),
            h("p", { class: "source example" }, fromViewers(14, 30)),
            h("p", { class: "quiet" }, OPT_IN.kept),
        ];
        const body =
            where === "unavailable"
                ? [h("p", { class: "lead" }, OPT_IN.unavailable), h("div", { class: "actions" }, h("button", { onclick: back }, OPT_IN.done))]
                : where === "guest"
                  ? [h("p", { class: "lead" }, OPT_IN.guest), ...lists, h("div", { class: "actions" }, h("button", { class: "primary", onclick: () => hooks.signIn() }, SIGN_IN), h("button", { onclick: back }, OPT_IN.done))]
                  : [
                        h("p", { class: "lead" }, where === "on" ? OPT_IN.on : OPT_IN.off),
                        ...lists,
                        notSaved ? h("p", { class: "quiet", role: "status" }, OPT_IN.not_saved) : null,
                        where === "on"
                            ? h("div", { class: "actions" }, h("button", { class: "primary", onclick: back }, OPT_IN.done), h("button", { onclick: () => set(false) }, OPT_IN.turn_off))
                            : // The safe choice is the one a hurried press lands on: it comes first and is the plain button's equal in size.
                              h("div", { class: "actions" }, h("button", { onclick: back }, OPT_IN.keep_off), h("button", { class: "primary", onclick: () => set(true) }, OPT_IN.turn_on)),
                    ];
        put(root, header(), h("main", { class: "sharing" }, h("h1", {}, SHARING_NAME), body));
    };

    const publish = async (mine) => {
        const body = h("main", { class: "publish" }, h("h1", {}, PUBLISH.name), h("p", { class: "quiet" }, "Reading…"));
        put(root, header(), body);
        if (!hooks.account) return put(body, h("h1", {}, PUBLISH.name), signInCard());
        let hosts;
        try {
            hosts = await hooks.myHosts();
        } catch (error) {
            if (mine()) put(body, h("h1", {}, PUBLISH.name), h("p", { class: "fault", role: "alert" }, `Your hosts could not be read: ${error?.message ?? error}`));
            return;
        }
        if (!mine()) return;
        if (hosts.length === 0) return put(body, h("h1", {}, PUBLISH.name), h("p", { class: "lead" }, PUBLISH.lead), h("p", { class: "card" }, PUBLISH.no_hosts));
        // WHAT IS CHOSEN: an ordinary video file, which the page cuts (cut.mjs); or the files of one already prepared.
        const file = h("input", { type: "file", id: "file", accept: "video/mp4,video/quicktime,.mp4,.m4v,.mov" });
        const files = h("input", { type: "file", multiple: true, id: "files" });
        const kind = (value, text, checked) => h("label", { class: "choice" }, h("input", { type: "radio", name: "kind", value, checked }), h("span", {}, text));
        const kinds = h("div", { class: "choices" }, kind("file", PUBLISH.kind_file, true), kind("prepared", PUBLISH.kind_prepared, false));
        const prepared = () => kinds.querySelector("input:checked").value === "prepared";
        const one = h("div", {}, h("label", { class: "field", for: "file" }, PUBLISH.file), file);
        const many = h("div", { hidden: true }, h("label", { class: "field", for: "files" }, PUBLISH.files), files);
        kinds.addEventListener("change", () => ((one.hidden = prepared()), (many.hidden = !prepared()), (fault.hidden = true)));
        const title = h("input", { type: "text", id: "title", maxlength: 200, autocomplete: "off" });
        const host = h("select", { id: "host" }, hosts.map((one) => h("option", { value: one.account }, `${one.account} (${one.domain})`)));
        // The level a hurried press lands on is the one already chosen: anyone signed in, each paying for their own watching.
        const level = (value, text, checked) => h("label", { class: "choice" }, h("input", { type: "radio", name: "read", value, checked }), h("span", {}, text));
        const pays = h("p", { class: "pays" }, PUBLISH.pays);
        const levels = h("div", { class: "choices", onchange: () => (pays.textContent = read() === 2 ? PUBLISH.pays : PUBLISH.pays_me) }, level(2, PUBLISH.signed_in, true), level(3, PUBLISH.only_me, false));
        const read = () => Number(levels.querySelector("input:checked").value);
        const progress = h("p", { class: "source", role: "status", hidden: true });
        const fault = h("p", { class: "fault", role: "alert", hidden: true });
        const note = h("p", { class: "quiet", id: "left-out", hidden: true });
        const reach = h("div", {});
        const says = (text) => ((progress.textContent = text), (progress.hidden = false));
        const fails = (text) => ((fault.textContent = text), (fault.hidden = false), (progress.hidden = true));
        const at = () => hosts.find((one) => one.account === host.value);
        const go = h("button", { class: "primary", id: "go", onclick: async () => {
            fault.hidden = true;
            const chosen = prepared() ? [...files.files] : [...file.files];
            if (chosen.length === 0 || title.value.trim() === "") return fails(PUBLISH.need);
            const big = prepared() && chosen.find((file) => file.size > MAX_BLOCK || file.size === 0);
            if (big) return fails(PUBLISH.too_big(big.name));
            const to = at().account;
            const level = read();
            go.disabled = true;
            note.hidden = true;
            try {
                if (prepared()) {
                    let done = 0;
                    says(PUBLISH.storing(done, chosen.length));
                    for (const file of chosen) {
                        await hooks.keep(to, new Uint8Array(await file.arrayBuffer()));
                        if (!mine()) return void hooks.giveUp(to);
                        says(PUBLISH.storing(++done, chosen.length));
                    }
                } else {
                    // THE FILE IS CUT AND STORED PIECE BY PIECE: each piece is stored before the next is made, and
                    // the manifest is written by the plugin from what was stored. A file that cannot be cut is
                    // refused before anything is stored.
                    says(PUBLISH.reading);
                    const cut = { segments: [] };
                    const gone = () => {
                        throw new Error("left");
                    };
                    const said = await cutFile(chosen[0], {
                        init: async (bytes) => (cut.init = await hooks.keep(to, bytes)),
                        segment: async (bytes, duration_ms, n, of) => {
                            cut.segments.push({ cid: await hooks.keep(to, bytes), duration_ms });
                            if (!mine()) gone();
                            says(PUBLISH.cutting(n + 1, of));
                        },
                    }, { ...hooks.cutter, span: hooks.span === true });
                    if (said.dropped.length) (note.textContent = PUBLISH.left_out(said.dropped.map((what) => (what === "audio" ? "a second sound track" : `a ${what} track`)).join(", "))), (note.hidden = false);
                    await hooks.write(to, { codecs: said.codecs, width: said.width, height: said.height, ...cut });
                }
                says(PUBLISH.adopting);
                const stored = await hooks.adopt(to, level);
                says(PUBLISH.publishing);
                await hooks.publish({ title: title.value.trim(), manifest: stored.manifest, hosts: [to], duration_ms: stored.duration_ms, width: stored.width, height: stored.height, bytes: stored.bytes, read: level });
                if (mine()) location.hash = "#/";
            } catch (error) {
                await Promise.resolve(hooks.giveUp(to)).catch(() => {});
                if (!mine()) return;
                // (The file's own fault is said as what it is and what to do; anything else as what failed.)
                fails(error instanceof Refusal ? CUT[error.code](error.about) : PUBLISH.failed(error?.message ?? error));
                go.disabled = false;
            }
        } }, PUBLISH.go);
        // STORING CONTACTS THE HOST: where the dock has not said yes for it, the button that asks stands in Publish's place.
        let asked = 0;
        const gate = async () => {
            const n = ++asked;
            go.hidden = true;
            put(reach);
            const may = await hooks.mayReach(at().domain).catch(() => false);
            if (!mine() || n !== asked) return;
            if (may === false) put(reach, reachCard(at().domain, gate, REACH.will_keep(at().domain)));
            else go.hidden = false;
        };
        host.addEventListener("change", gate);
        // (What was said of the last press is not said of the next choice.)
        for (const field of [file, files, title]) field.addEventListener("input", () => (fault.hidden = true));
        put(
            body,
            h("h1", {}, PUBLISH.name),
            h("p", { class: "lead" }, PUBLISH.lead),
            kinds,
            one,
            many,
            h("label", { class: "field", for: "title" }, PUBLISH.title),
            title,
            h("label", { class: "field", for: "host" }, PUBLISH.host),
            host,
            h("p", { class: "field" }, PUBLISH.who),
            levels,
            pays,
            reach,
            progress,
            note,
            fault,
            h("div", { class: "actions" }, go),
        );
        await gate();
    };

    // The app's own navigation, in the app (the dock's bar holds none of it).
    const header = () =>
        h(
            "nav",
            { class: "top" },
            h("a", { href: "#/", class: "name" }, "PsiTube"),
            hooks.account ? h("a", { href: "#/publish" }, "Publish") : null,
            hooks.canShare && hooks.account ? h("a", { href: "#/sharing" }, "Sharing") : null,
            // WHO IS SIGNED IN is the dock's to show, in its own bar: inside the dock this page does not say it again.
            hooks.account ? (hooks.framed ? null : h("span", { class: "quiet account" }, hooks.account)) : h("button", { onclick: () => hooks.signIn() }, SIGN_IN),
        );

    const draw = () => {
        const mine = ((n) => () => n === drawn)(++drawn);
        stop?.();
        stop = null;
        const place = placeOf(location.hash);
        if (place.screen === "sharing") sharing();
        else if (place.screen === "publish") void publish(mine);
        else if (place.screen === "video") void video(place.id, mine);
        else void latest(mine);
    };

    addEventListener("hashchange", draw);
    // The file is the truth once it is read; the device's copy stands until then, and where it cannot be read.
    settings.subscribe(() => placeOf(location.hash).screen !== "latest" && draw());
    draw();
    return { settings };
};
