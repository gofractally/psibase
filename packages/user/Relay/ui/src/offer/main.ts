// THE WINDOW ANOTHER NETWORK'S RELAY PAGE OPENS HERE (../lib/talk.ts).
//
// "WHICH NETWORK IS THIS?" is answered with this network's own public
// word, exported by its relay app's plugin (`own_claim`, `export_name`)
// and its picture from its own branding host: nobody need be signed in
// and nothing is signed.
//
// "CONNECT MY NETWORK HERE TOO" (after that page connected this network
// there, for a person with an account on both): what the asking network
// says of itself is shown as this network's relay plugin reads it
// (`offered`), and ONE button, Connect, is this network's relay app's own
// transaction (`connect`), signed by the account signed in here. The
// asking page repeats its request until it is answered, so a round of
// signing in (which leaves this document and comes back) loses nothing.
import { type ClientPluginState, account, clientPlugin } from "@psibase/common-lib";

import { type Connect, askerOf, dockFrom, fromPlugin, readMessage, toPlugin } from "@/lib/talk";

import { ALREADY_HERE, ANSWERED, ASKS_NOTE, BACK_TO_IT, CONNECTING, NOBODY_ASKED, SECURED, SIGN_IN_FIRST, WAITING, answeredTo, asksToConnect, connectedHere } from "./words";

type Said = { chain: string; this_network: boolean; channel: string | null; name: string; description: string; any_one_producer: boolean };
type Methods = {
    own_claim: { args: Record<string, never>; result: string };
    export_name: { args: { changes_known: number | null }; result: string };
    offered: { args: { claim: string; name: string | null }; result: Said };
    connect: { args: { claim: string; name: string | null; provider: string }; result: { name: string } };
};
const plugin = clientPlugin<Methods, Record<string, never>>();
const $ = <T extends HTMLElement = HTMLElement>(name: string) => document.getElementById(name) as T;
const opener = (): Window | null => (window.opener && window.opener !== window ? (window.opener as Window) : null);
const plain = (error: unknown) => String((error as Error)?.message ?? error).replace(/^[a-z-]+: /, "").slice(0, 300);

let state: ClientPluginState = plugin.state();
/** The one site this window answers: the first that asked. Under the dock, the app its home page said asks. */
let site = "";
let app = "";
let told = "";
/** What to do once the plugin can be asked (a window still starting). */
let pending: (() => void) | null = null;
/** The request to connect the asking network here: as asked, what it says, and how far it is. */
let asked: { message: Connect; network: string; said: Said | null; busy: boolean; done: boolean } | null = null;

const draw = (what: string, note = "", bad = false) => {
    $("what").textContent = what;
    $("note").textContent = note;
    $("note").className = bad ? "note bad" : "note";
};
draw(opener() ? WAITING : NOBODY_ASKED);
const tell = (said: object) => opener()?.postMessage(said, site);
const whenReady = (run: () => void) => {
    if (state.status === "starting") pending = run;
    else run();
};

const drawAsk = () => {
    if (!asked) return;
    const { said, network, busy, done } = asked;
    $("ask").hidden = !said || done;
    if (!said || done) return;
    draw(asksToConnect(network), state.user ? ASKS_NOTE : SIGN_IN_FIRST);
    $("ask-name").textContent = said.name || network;
    $("ask-description").textContent = said.description;
    $("ask-address").textContent = network;
    $("ask-secured").textContent = said.any_one_producer ? SECURED.one : SECURED.many;
    $("ask-connect").hidden = !state.user;
    $<HTMLButtonElement>("ask-connect").disabled = busy;
    $("ask-connect").textContent = busy ? CONNECTING : "Connect";
    $("ask-signin").hidden = !!state.user;
};
const finished = (name: string, already: boolean) => {
    if (!asked) return;
    asked.done = true;
    tell({ relay: 1, type: "connected", id: asked.message.id, name });
    $("ask").hidden = true;
    draw(already ? ALREADY_HERE : connectedHere(name || asked.network), BACK_TO_IT);
};
const args = (message: Connect) => ({ claim: toPlugin(message.claim), name: message.name.length ? toPlugin(message.name) : null });
/** What the asking network says of itself, read by this network's relay plugin: shown before anything is signed. */
const readAsked = async () => {
    if (!asked || asked.said) return;
    const mine = asked;
    try {
        const said = await plugin.call("offered", args(mine.message));
        if (asked !== mine) return;
        if (said.this_network) throw new Error("that is this network itself");
        mine.said = said;
        if (said.channel) return finished(said.name, true);
        drawAsk();
    } catch (error) {
        if (asked !== mine) return;
        tell({ relay: 1, type: "failed", id: mine.message.id, why: plain(error) });
        draw(plain(error), "", true);
    }
};
$("ask-signin").addEventListener("click", () => void account.signIn());
$("ask-connect").addEventListener("click", () => {
    if (!asked || !asked.said || asked.busy || asked.done) return;
    const mine = asked;
    mine.busy = true;
    $("ask-bad").textContent = "";
    drawAsk();
    plugin
        .call("connect", { ...args(mine.message), provider: mine.network })
        .then((linked) => finished(linked.name || mine.said?.name || "", false))
        .catch((error: unknown) => {
            // (Not connected: said here, and the person may press again; the asking page goes on waiting.)
            $("ask-bad").textContent = plain(error);
        })
        .finally(() => {
            mine.busy = false;
            drawAsk();
        });
});

window.addEventListener("message", (event: MessageEvent) => {
    if (!opener() || event.source !== opener()) return;
    const asker = askerOf(event.origin);
    if (!asker || event.origin === window.location.origin) return;
    if (site && site !== event.origin) return;
    if (asker.through === "home") {
        const from = dockFrom(event.data);
        if (from !== null) {
            app = from;
            return;
        }
        // (Through the dock, only for that network's relay app.)
        if (app !== "relay") return;
    }
    const message = readMessage(event.data);
    if (message?.type === "connect") {
        // (Repeated until answered: taken once.)
        if (asked?.message.id === message.id) return;
        site = event.origin;
        asked = { message, network: asker.network, said: null, busy: false, done: false };
        return whenReady(() => void readAsked());
    }
    if (message?.type !== "which" || told === message.id) return;
    site = event.origin;
    told = message.id;
    const id = message.id;
    whenReady(async () => {
        try {
            const claim = fromPlugin(await plugin.call("own_claim", {}));
            // (No name it can prove yet: it is connected unnamed, and named later.)
            const name = await plugin.call("export_name", { changes_known: null }).then(fromPlugin, () => new Uint8Array());
            // ITS PICTURE, as this network's own branding host serves it (at most 32 KiB; none: no bytes). The asking
            // page shows it only if it hashes to what the name's proof says.
            const logo = await fetch(`https://branding.${window.location.host.split(".").slice(1).join(".")}/network_logo`, { credentials: "omit" })
                .then(async (reply) => (reply.ok ? new Uint8Array(await reply.arrayBuffer()) : new Uint8Array()))
                .then((got) => (got.length <= 32 * 1024 ? got : new Uint8Array()))
                .catch(() => new Uint8Array());
            tell({ relay: 1, type: "offered", id, claim, name, logo });
            draw(ANSWERED, answeredTo(asker.network));
        } catch (error) {
            tell({ relay: 1, type: "failed", id, why: plain(error) });
            draw(plain(error), "", true);
        }
    });
});

plugin.onState((next) => {
    const starting = state.status === "starting";
    const user = state.user;
    state = next;
    if (starting && next.status !== "starting" && pending) {
        const go = pending;
        pending = null;
        go();
    }
    if (next.user !== user) drawAsk();
});
