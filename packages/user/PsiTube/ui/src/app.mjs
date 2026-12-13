// PSITUBE'S PAGE. It draws what its hooks answer and tells them what the
// person did; it makes no request of its own.
//
// THE HOOKS (`start(root, hooks)`): what the page stands on. The real ones
// (`real.mjs`) answer from the app's client plugin and the player
// (DESIGN.md, 3); dummy ones answer from memory where the page is worked on.
//   account      the signed-in account's name; "": nobody
//   framed       whether the page is inside the dock (which shows the account in its own bar)
//   canShare     whether this browser can share at all (RTCPeerConnection)
//   openSettings common-lib's; with `seal`, `store`, `cache` (settings.ts)
//   latest()     -> { videos, signIn }   signIn: the node asks for a sign-in before more is answered
//   video(id)    -> a video's record, or null
//   play(video, { sharing }, tell) -> stop()
//                tell({ played, peers }) as segments arrive; tell({ fault }) when it cannot play. `sharing` false: THE PLAYER LOADS NO SHARING
//                CODE AND OPENS NO CONNECTION TO ANYBODY BUT THE HOST.
//   signIn()     the person asked to sign in
import { mayShare, openPsiTubeSettings, paysLine, sharingState, sourceLine } from "./sharing.mjs";
import { OPT_IN, SHARING_NAME, SIGN_IN, SIGN_IN_TO_BROWSE, fromViewers } from "./words.mjs";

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

/** The place in the page: "" the latest videos; "v/<id>" a video; "sharing" the setting's own screen. */
const placeOf = (hash) => {
    const at = hash.replace(/^#\/?/, "");
    if (at === "sharing") return { screen: "sharing" };
    const video = /^v\/([1-9][0-9]{0,19})$/.exec(at);
    return video ? { screen: "video", id: video[1] } : { screen: "latest" };
};

export const start = (root, hooks) => {
    const settings = openPsiTubeSettings(hooks);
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
        const where = state();
        const frame = h("div", { class: "player" }, tile(record));
        const line = h("p", { class: "source", "aria-live": "polite", hidden: true });
        const pays = h("p", { class: "pays" }, paysLine(where, null, record, hooks.account));
        const fault = h("p", { class: "fault", role: "alert", hidden: true });
        put(body, 
            frame,
            h("h1", {}, record.title),
            h("p", { class: "quiet" }, `${record.owner} · ${clock(record.duration_ms)} · ${record.width}×${record.height}`),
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

    // The app's own navigation, in the app (the dock's bar holds none of it).
    const header = () =>
        h(
            "nav",
            { class: "top" },
            h("a", { href: "#/", class: "name" }, "PsiTube"),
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
        else if (place.screen === "video") void video(place.id, mine);
        else void latest(mine);
    };

    addEventListener("hashchange", draw);
    // The file is the truth once it is read; the device's copy stands until then, and where it cannot be read.
    settings.subscribe(() => placeOf(location.hash).screen !== "latest" && draw());
    draw();
    void settings.load();
    return { settings };
};
