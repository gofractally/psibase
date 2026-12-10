// The bridge's check window: see check.html and LANDING-FLOW.md.
//
// It is opened by the bridge's page of ANOTHER chain and talks to that
// page by window messages (../lib/talk.ts). Who asks is the origin the
// browser puts on a message from the window that opened this one; no
// word of a message says it. The words and rules are in ./words.ts
// (pure, tested); this file draws and calls this chain's own plugin.
import { type ClientPluginState, account, clientPlugin } from "@psibase/common-lib";

import { type Carried, fromPlugin, toPlugin } from "@/lib/plugin";

import { type Answer, type Fresh, type Heard, type Here, type Offered, type Post, type Posted, type Want, askerOfSite, dockFrom, newId, providerOfSite, readMessage } from "@/lib/talk";

import {
    ALREADY,
    type Asked,
    NOTHING_ASKED,
    TOLD_WHICH,
    NO_OPENER,
    POSTING,
    byItself,
    askView,
    askWhat,
    fromNote,
    fromWords,
    hostsToAllow,
    isNotAllowed,
    plainWords,
    postFrom,
    postWhat,
    postView,
    posted,
    type Held,
    readHeld,
    writeHeld,
    tooManyByItself,
    whoDelivers,
} from "./words";

type Methods = {
    asked: { args: { from_chain: string; body: string }; result: Asked };
    known_site: { args: { site: string }; result: boolean };
    know_site: { args: { site: string }; result: null };
    follows: { args: { from_chain: string }; result: number };
    receive_given: { args: { from_chain: string; seq: number; body: string; proof: Carried }; result: { text: string; taken: boolean } };
    offer: { args: Record<string, never>; result: { chain: string; name: string; claim: Carried; name_proof: Carried } };
};
type Events = { transfers_changed: Record<string, never> };

const plugin = clientPlugin<Methods, Events>();
const $ = <T extends HTMLElement>(name: string) => document.getElementById(name) as T;
const show = (name: string, on: boolean) => {
    $(name).hidden = !on;
};

/**
 * What this window holds of the exchange. Kept for this tab only, so that
 * signing in (which leaves this document and comes back) loses nothing:
 * the site that asked, as the browser named it, and what it asked.
 */
const KEY = "bridge:check";
const kept = (): Held => readHeld(sessionStorage.getItem(KEY));
const window_id = newId();
/** This window held nothing from before: it is a new one, not an earlier one brought forward. Said to its opener once. */
let isNew = sessionStorage.getItem(KEY) === null;
const held = kept();
const keep = () => sessionStorage.setItem(KEY, writeHeld(held));

let state: ClientPluginState = plugin.state();
let seen: Asked | null = null;
let known = false;
let busy = false;
/** Why this chain's bridge could not be asked about what is in hand. */
let failed = "";
/** The receipt's line holds what is waited for, not what a press said. */
let waitNote = false;
/** The transfer this window tried to receive by itself (its message's id): once each. */
let tried = "";
/** Why this chain could not say where it is, for the proof to start from. */
let wantFailed = "";
/** What this window said of its own network to a page that asked which it is (shown where nothing else is). */
let toldWhich = "";
let pendingWhich: (() => Promise<void>) | null = null;
const opener = (): Window | null => (window.opener && window.opener !== window ? (window.opener as Window) : null);

/** A message to the page that opened this window: to the origin that asked, and no other. */
const tell = (message: Heard | Answer | Want | Posted | Here | Fresh | Offered) => {
    if (held.site) opener()?.postMessage(message, held.site);
};

/**
 * WHO ASKS, as it is shown: the other network's bridge. Where its home
 * page opened this window and passes the bridge's messages on (the
 * bridge under the dock), that is said beside it.
 */
const siteName = () => {
    const asker = held.site ? askerOfSite(held.site) : null;
    if (!asker) return (held.site ?? "").replace(/^https:\/\//, "");
    return asker.through === "home" ? `bridge.${asker.network} (through home.${asker.network})` : `bridge.${asker.network}`;
};
/** This network and the one that asks, as a person knows them: by their addresses. */
const thisNetwork = () => providerOfSite(window.location.origin) ?? window.location.host;
const otherNetwork = () => (held.site ? askerOfSite(held.site)?.network : null) ?? "the other network";
// (Under the dock, the app the other network's home page said the messages are from is `held.app`: kept with the
// rest, because the dock says it ONCE, to the first document of this window, and signing in here loads another.)

const draw = () => {
    $("who").textContent = state.status === "starting" ? "Connecting" : state.user ? `@${state.user}` : "Not signed in";
    const nothing = !held.ask && !held.post;
    // WHO DELIVERS HERE, before anything is answered or received: the account signed in on this network.
    const who = whoDelivers({ user: nothing ? "" : (state.user ?? ""), here: thisNetwork(), sender: seen?.sender ?? "", there: otherNetwork() });
    show("as", !!who.you);
    $("as-you").textContent = who.you;
    show("as-differs", !!who.differs);
    $("as-differs").textContent = who.differs;
    show("idle", nothing);
    $("idle-text").textContent = toldWhich ? `${siteName()}: ${toldWhich}` : opener() ? NOTHING_ASKED : NO_OPENER;
    show("ask", !!held.ask && !held.post);
    show("post", !!held.post);
    if (held.ask && !held.post) {
        $("ask-site").textContent = siteName();
        $("ask-what").textContent = seen ? askWhat(seen) : failed || "…";
        $("ask-from").textContent = seen ? fromWords(seen.from) : "";
        // (Behind the (i): when the name was confirmed. Shown on a press, and it stays.)
        const more = seen ? fromNote(seen.from) : "";
        show("ask-from-info", !!more);
        $("ask-from-note").textContent = more;
        if (!more) show("ask-from-note", false);
        const view = askView({ starting: state.status === "starting", signedIn: !!state.user, known, answered: held.answered, seen, site: siteName(), user: state.user ?? "" });
        show("ask-signin", view.signIn);
        show("ask-without", view.without);
        show("ask-yes", view.yes);
        show("ask-first", !!view.first);
        $("ask-first").textContent = view.first;
        ($("ask-yes") as HTMLButtonElement).disabled = busy;
        ($("ask-without") as HTMLButtonElement).disabled = busy;
        const said = $("ask-answer");
        said.hidden = !view.note;
        said.className = view.kind;
        said.textContent = view.note;
    }
    if (held.post) {
        $("post-what").textContent = seen ? postWhat(seen) : failed || "…";
        $("post-from").textContent = seen ? postFrom(seen, held.post.seq) : "";
        const view = postView({ starting: state.status === "starting", signedIn: !!state.user, proof: !!held.post.proof, site: siteName() });
        ($("post-go") as HTMLButtonElement).disabled = busy || !view.go;
        show("post-signin", view.signIn);
        // (What a press said stays until the next press; before one, what is waited for.)
        if (view.note || waitNote) {
            const failedHere = !!wantFailed && !view.signIn;
            $("post-said").className = failedHere ? "bad" : "note";
            $("post-said").textContent = failedHere ? wantFailed : view.note;
        }
        waitNote = !!view.note;
    }
};

/** Reads what this chain's bridge says of the body in hand, and answers a known site at once. */
const read = async () => {
    const about = held.post ?? held.ask;
    if (!about || state.status === "starting") return draw();
    failed = "";
    draw();
    try {
        seen = await plugin.call("asked", { from_chain: about.fromChain, body: about.body });
        known = held.site && state.user ? await plugin.call("known_site", { site: held.site }) : false;
    } catch (error) {
        seen = null;
        failed = plainWords(error);
        return draw();
    }
    draw();
    if (held.post && !held.post.proof) void wantProof(held.post);
    maybeByItself();
    // A site answered before is answered without a press; a new one waits for the press.
    if (held.ask && !held.post && held.answered === null && known && state.user) void answer();
};

const answer = async () => {
    if (!held.ask || !seen || !held.site || busy) return;
    busy = true;
    draw();
    try {
        // (Remembered for an account: without one, each answer is a press.)
        if (state.user) {
            await plugin.call("know_site", { site: held.site });
            known = true;
        }
        held.answered = seen.ok;
        keep();
        // Yes or no, and this chain's id. The reason is said here, not there.
        tell({ bridge: 1, type: "answer", id: held.ask.id, ok: seen.ok, chain: seen.here });
    } catch (error) {
        $("ask-answer").hidden = false;
        $("ask-answer").className = "bad";
        $("ask-answer").textContent = plainWords(error);
    }
    busy = false;
    draw();
};

/**
 * RECEIVES the transfer on this chain: one transaction, the bridge's own
 * `receive`, with the proof the sending page handed over, attached by
 * the relay app's plugin as it was given. Nobody outside is asked.
 *
 * THE ONE PLACE THAT DECIDES HOW THE PROOF IS HAD.
 */
const receiveIt = async (post: Post) => plugin.call("receive_given", { from_chain: post.fromChain, seq: Number(post.seq), body: post.body, proof: toPlugin(post.proof ?? new Uint8Array()) });

/** Tells the sending page where this chain is, so that the proof it exports starts there. */
const wantProof = async (post: Post) => {
    wantFailed = "";
    try {
        tell({ bridge: 1, type: "want", id: post.id, changes: await plugin.call("follows", { from_chain: post.fromChain }) });
    } catch (error) {
        // Said where the person looks, in place of what was waited for.
        wantFailed = plainWords(error);
        draw();
    }
};

/** How many transfers this window received today for a site without being pressed: kept on this device. */
const dayKey = (site: string) => `bridge:by-itself:${site}:${new Date().toISOString().slice(0, 10)}`;
const countToday = (site: string) => Number(localStorage.getItem(dayKey(site)) ?? "0") || 0;

/**
 * WITH ITS PROOF IN HAND: the transfer is received without a further
 * press where the rule allows (`byItself`), once for a transfer. Where it
 * does not, or that fails, the button is there.
 */
const maybeByItself = () => {
    const post = held.post;
    if (!post?.proof || !held.site || !seen || busy || tried === post.id) return;
    const answeredThis = held.answered === true && held.ask?.body === post.body;
    const may = byItself({ signedIn: state.user ?? "", known, asked: seen, answeredThis, today: countToday(held.site) });
    if (may === "no") return;
    tried = post.id;
    if (may === "limit") {
        waitNote = false;
        $("post-said").className = "note";
        $("post-said").textContent = tooManyByItself(siteName());
        return;
    }
    localStorage.setItem(dayKey(held.site), String(countToday(held.site) + 1));
    void postReceipt();
};

const postReceipt = async () => {
    const post = held.post;
    if (!post || !post.proof || !held.site || busy || !state.user) return;
    busy = true;
    waitNote = false;
    $("post-said").className = "note";
    $("post-said").textContent = POSTING;
    show("post-do", false);
    draw();
    try {
        const done = await receiveIt(post);
        const already = done.text.startsWith(ALREADY);
        $("post-said").className = "good";
        // (Received already: this press delivered nothing, and names nobody.)
        const by = already ? "" : (state.user ?? "");
        $("post-said").textContent = already ? ALREADY : seen ? posted(seen, by) : done.text;
        tell({ bridge: 1, type: "posted", id: post.id, ok: true, by });
    } catch (error) {
        $("post-said").className = "bad";
        $("post-said").textContent = plainWords(error);
        const provider = providerOfSite(held.site);
        if (isNotAllowed(error) && provider) {
            $("post-do").textContent = hostsToAllow(provider);
            show("post-do", true);
        }
        tell({ bridge: 1, type: "posted", id: post.id, ok: false, by: "" });
    }
    busy = false;
    draw();
};

window.addEventListener("message", (event: MessageEvent) => {
    // Only the window that opened this one, and only another chain's bridge.
    if (!opener() || event.source !== opener()) return;
    // EXACTLY TWO ORIGINS of another network may ask: its bridge page, and its home page (the dock), which
    // first says which of its apps the messages are from.
    const asker = askerOfSite(event.origin);
    if (!asker || event.origin === window.location.origin) return;
    // One site for the life of this window: the first that asked.
    if (held.site && held.site !== event.origin) return;
    if (asker.through === "home") {
        const from = dockFrom(event.data);
        if (from !== null) {
            held.app = from;
            keep();
            return;
        }
        if (held.app !== "bridge") return;
    }
    const message = readMessage(event.data);
    if (!message) return;
    if (isNew && (message.type === "ask" || message.type === "post")) {
        // (To the site that asks, once it is known: a page that had a window of this network open before says so.)
        isNew = false;
        held.site = event.origin;
        tell({ bridge: 1, type: "fresh", id: window_id });
    }
    if (message.type === "network") {
        // "WHICH NETWORK ARE YOU?", asked by a page that wants to connect this network there. What is answered is
        // this network's own public word (its relay's): nobody need be signed in, and nothing is signed here.
        held.site = event.origin;
        keep();
        tell({ bridge: 1, type: "heard", id: message.id });
        const id = message.id;
        const answer = async () => {
            try {
                const offer = await plugin.call("offer", {});
                tell({ bridge: 1, type: "offered", id, chain: offer.chain, claim: fromPlugin(offer.claim), name: fromPlugin(offer.name_proof) });
                toldWhich = TOLD_WHICH;
            } catch (error) {
                toldWhich = plainWords(error);
            }
            draw();
        };
        // (Asked of the plugin once it can be: a window still starting answers when it has.)
        if (state.status === "starting") pendingWhich = answer;
        else void answer();
        return;
    }
    if (message.type === "ask") {
        const fresh = !held.ask || held.ask.id !== message.id;
        held.site = event.origin;
        if (fresh) {
            held.ask = message;
            held.post = null;
            held.answered = null;
            seen = null;
        }
        keep();
        tell({ bridge: 1, type: "heard", id: message.id });
        // (Asked again after it was answered: the answer again.)
        if (!fresh && held.answered !== null && seen) tell({ bridge: 1, type: "answer", id: message.id, ok: held.answered, chain: seen.here });
        if (fresh) void read();
    } else if (message.type === "post") {
        const fresh = !held.post || held.post.id !== message.id || held.post.seq !== message.seq;
        held.site = event.origin;
        if (fresh) {
            held.post = message;
            seen = null;
            waitNote = true;
        } else if (message.proof && held.post) {
            // (The same transfer again, now with its proof.)
            held.post = { ...held.post, proof: message.proof };
        }
        maybeByItself();
        keep();
        tell({ bridge: 1, type: "heard", id: message.id });
        if (fresh) void read();
        else draw();
        // WITHOUT ITS PROOF: the sending page is told where this chain is, and posts again with it.
        // (A new one is told by `read`, once this chain's plugin can be asked.)
        if (!fresh && held.post && !held.post.proof && state.status !== "starting") void wantProof(held.post);
    }
});

$("ask-from-info").addEventListener("click", () => show("ask-from-note", $("ask-from-note").hidden));
$("ask-yes").addEventListener("click", () => void answer());
$("ask-signin").addEventListener("click", () => void account.signIn());
$("ask-without").addEventListener("click", () => void answer());
$("post-signin").addEventListener("click", () => void account.signIn());
$("post-go").addEventListener("click", () => void postReceipt());

// "HERE", to the page that opened this window, while it is open: a sending page that came back from the
// wallet is a new document and gets this window back from the message's source.
// IT SPEAKS FIRST (DOCK-APPS.md section 7): before any site has asked, the same word goes to whoever opened this
// window, whose origin is not known yet. It carries nothing but this window's own random id; the dock answers it
// with which app asks, and only then is anything read.
const hereMessage = (): Here => ({ bridge: 1, type: "here", id: window_id });
const sayHere = () => (held.site ? tell(hereMessage()) : opener()?.postMessage(hereMessage(), "*"));
sayHere();
window.setInterval(sayHere, 1000);

plugin.onState((next) => {
    const user = state.user;
    const starting = state.status === "starting";
    state = next;
    if (starting && next.status !== "starting" && pendingWhich) {
        const answer = pendingWhich;
        pendingWhich = null;
        void answer();
    }
    if ((starting && next.status !== "starting") || next.user !== user) void read();
    else draw();
});
draw();
void read();
