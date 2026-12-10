// "WHICH NETWORK IS THIS?", answered for a page of another network's
// relay app that wants to connect this network there (../lib/talk.ts).
// The answer is this network's own public word, exported by its relay
// app's plugin (`own_claim`, `export_name`): nobody need be signed in and
// nothing is signed here.
import { type ClientPluginState, clientPlugin } from "@psibase/common-lib";

import { askerOf, dockFrom, fromPlugin, readMessage } from "@/lib/talk";

import { ANSWERED, NOBODY_ASKED, WAITING, answeredTo } from "./words";

type Methods = {
    own_claim: { args: Record<string, never>; result: string };
    export_name: { args: { changes_known: number | null }; result: string };
};
const plugin = clientPlugin<Methods, Record<string, never>>();
const $ = (name: string) => document.getElementById(name)!;
const opener = (): Window | null => (window.opener && window.opener !== window ? (window.opener as Window) : null);

let state: ClientPluginState = plugin.state();
/** The one site this window answers: the first that asked. Under the dock, the app its home page said asks. */
let site = "";
let app = "";
let answered = "";
let pending: (() => void) | null = null;

const draw = (what: string, note = "", bad = false) => {
    $("what").textContent = what;
    $("note").textContent = note;
    $("note").className = bad ? "note bad" : "note";
};
draw(opener() ? WAITING : NOBODY_ASKED);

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
    if (message?.type !== "which" || answered === message.id) return;
    site = event.origin;
    answered = message.id;
    const id = message.id;
    const tell = (said: object) => opener()?.postMessage(said, site);
    const answer = async () => {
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
            const why = String((error as Error)?.message ?? error).replace(/^[a-z-]+: /, "").slice(0, 300);
            tell({ relay: 1, type: "failed", id, why });
            draw(why, "", true);
        }
    };
    // (Asked of the plugin once it can be: a window still starting answers when it has.)
    if (state.status === "starting") pending = () => void answer();
    else void answer();
});

plugin.onState((next) => {
    const starting = state.status === "starting";
    state = next;
    if (starting && next.status !== "starting" && pending) {
        const go = pending;
        pending = null;
        go();
    }
});
