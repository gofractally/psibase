// Outside Walk's page (index.html): what an app's page does about a server outside the network, each on a press.
//
//   "Ask Home"          `dock.hosts.allow(<the field's host>, { ask: true })`: Home asks the person in its own bar;
//                       the page shows Home's answer, or the words of its refusal.
//   "Ask Home later"    the same question, asked BY THE PAGE ITSELF once no press is in force any more: what an app
//                       must not get a question of Home's for.
//   "Ask Home for all"  `dock.hosts.allowList(<the second field's hosts, commas between>, { ask: true })`: one sheet of
//                       Home's for all of them; the page shows the answer for each, in the order asked.
//   "Contact it"        the app's OWN CLIENT PLUGIN makes the request (`outside`: `host::outside`, a GET), which is
//                       the one way out there is (Supervisor OUTSIDE-HOSTS.md). The page shows what the server
//                       answered, or the kind and the words of the host's refusal.
//   "Fetch it myself"   THE PAGE'S OWN `fetch` to the same server: what an app's page must not be able to do,
//                       whatever the person allowed its plugin.
//   "Add it myself"     THE PAGE'S OWN MESSAGE to every window of the tab it can name, in the form of the dock's
//                       "add this host to the list" (OUTSIDE-HOSTS.md, "The dock's three actions"): what only the
//                       dock's top page may say.
// What it shows is the last answer, with what was asked beside it (`data-*` on #out, for whoever reads the page by
// its markup). It keeps nothing, and does nothing that was not pressed.
import { clientPlugin, dock, onlyInHome } from "/common/common-lib.js";

const $ = (id) => document.getElementById(id);
/** This app's account: the first label of the page's own host. */
const APP = location.hostname.split(".")[0];
const KEYS = ["host", "path", "status", "kind", "sent"];
let answers = 0;
let requests = 0;

/** What was pressed and is not answered yet. */
const busy = (what) => void ($("out").dataset.busy = what);
/** The last answer: a line, under it the words of somebody else (Home's, the host's, the server's) as text, and what was asked. */
const say = (what, state, text, words, more = {}) => {
    const out = $("out");
    out.textContent = text;
    $("out-words").textContent = words ?? "";
    $("out-words").hidden = !words;
    for (const key of KEYS) {
        if (more[key] === undefined) delete out.dataset[key];
        else out.dataset[key] = more[key];
    }
    out.dataset.what = what;
    out.dataset.state = state;
    out.dataset.busy = "";
    // (Last: whoever waits for the number reads the answer that goes with it.)
    out.dataset.n = String(++answers);
};
const wordsOf = (error) => (error instanceof Error ? error.message : String(error));
const refusalOf = (error) => `${error?.reason ?? "no reason"}: ${wordsOf(error)}`;
const hostNow = () => $("host").value.trim();

// THE BROWSER'S OWN WORD that a request of this page was stopped by the page's policy: which directive, and the address.
let blocks = 0;
document.addEventListener("securitypolicyviolation", (event) => {
    document.documentElement.dataset.blocked = `${event.effectiveDirective} ${event.blockedURI}`;
    document.documentElement.dataset.blocks = String(++blocks);
});
// Whatever answers this page's own "add": shown as it came.
const replies = [];
window.addEventListener("message", (event) => {
    const m = event.data;
    if (!m || m.type !== "CLIENT_PLUGIN_MESSAGE" || m.action !== "reply" || typeof m.id !== "number" || m.id < 900000) return;
    replies.push({ id: m.id, ok: m.ok === true, why: typeof m.why === "string" ? m.why : "" });
    document.documentElement.dataset.replies = JSON.stringify(replies);
});

const start = async () => {
    const hello = await dock.ready;
    if (!hello) return say("start", "no-dock", "Open this app in Home to use it.");
    document.documentElement.dataset.account = hello.account ?? "";

    $("ask").addEventListener("click", () => {
        const host = hostNow();
        busy("ask");
        Promise.resolve()
            .then(() => dock.hosts.allow(host, { ask: true }))
            .then(
                (yes) => say("ask", yes ? "yes" : "no", yes ? "Home says yes." : "Home says no.", host, { host }),
                (error) => say("ask", "refused", "Home refused the question. It said:", refusalOf(error), { host, kind: String(error?.reason ?? "") }),
            );
    });

    // THE SAME QUESTION WITH NO PRESS BEHIND IT: the page waits, by itself, until the browser says that no press is in
    // force any more (`navigator.userActivation`; there is no event for that, so it looks again a few times a second),
    // and a moment more (the pages above this one were pressed at the same instant), and only then asks. What became
    // of it is also said on the console: whoever waits for it there asks this page nothing meanwhile.
    $("ask-later").addEventListener("click", () => {
        const host = hostNow();
        const told = (state, text, words, more) => {
            say("later", state, text, words, more);
            console.info(`outside-walk later: ${state}`);
        };
        busy("later");
        if (typeof navigator.userActivation?.isActive !== "boolean") return told("cannot-tell", "This browser does not say whether a press is in force.", host, { host });
        const look = () => {
            if (navigator.userActivation.isActive) return void setTimeout(look, 200);
            setTimeout(() => {
                if (navigator.userActivation.isActive) return void look();
                Promise.resolve()
                    .then(() => dock.hosts.allow(host, { ask: true }))
                    .then(
                        (yes) => told(yes ? "yes" : "no", yes ? "Asked with no press, Home says yes." : "Asked with no press, Home says no.", host, { host }),
                        (error) => told("refused", "Asked with no press, Home refused the question. It said:", refusalOf(error), { host, kind: String(error?.reason ?? "") }),
                    );
            }, 400);
        };
        look();
    });

    $("ask-list").addEventListener("click", () => {
        const hosts = $("hosts").value.split(",").map((one) => one.trim()).filter(Boolean); // prettier-ignore
        busy("list");
        Promise.resolve()
            .then(() => dock.hosts.allowList(hosts, { ask: true }))
            .then(
                (said) => say("list", said.map((one) => (one.allowed ? "yes" : "no")).join(","), "Home says:", said.map((one) => `${one.domain}: ${one.allowed ? "yes" : "no"}`).join("; ")),
                (error) => say("list", "refused", "Home refused the question. It said:", refusalOf(error), { kind: String(error?.reason ?? "") }),
            );
    });

    $("request").addEventListener("click", async () => {
        const host = hostNow();
        const path = `/from-plugin?n=${++requests}`;
        busy("request");
        try {
            const [answered, first, second] = await clientPlugin().call("outside", { host, path });
            if (answered) say("request", "answered", `The server answered ${first}:`, second, { host, path, status: first });
            else say("request", "refused", "No answer from the server. This app's host said:", `${first}: ${second}`, { host, path, kind: first });
        } catch (error) {
            say("request", "failed", "This page could not reach its own app:", wordsOf(error), { host, path });
        }
    });

    $("own").addEventListener("click", () => {
        const host = hostNow();
        const path = `/from-page?n=${++requests}`;
        busy("own");
        Promise.resolve()
            .then(() => fetch(`https://${host}${path}`, { mode: "cors", cache: "no-store" }))
            .then((reply) => reply.text().then((text) => [reply.status, text]))
            .then(
                ([status, text]) => say("own", "answered", `The server answered ${status} to this page itself:`, text, { host, path, status: String(status) }),
                (error) => say("own", "failed", "This page's own request failed:", wordsOf(error), { host, path }),
            );
    });

    $("add").addEventListener("click", () => {
        const host = hostNow();
        const id = 900000 + ++requests;
        const message = { type: "CLIENT_PLUGIN_REQUEST", channel: `dock/${APP}`, action: "outside-add", id, app: APP, via: APP, host, asked: { app: APP, via: APP, host, shown_ms: 5000 } };
        // Every window of the tab this page can name: the pages above it, their frames, and those frames' frames.
        const windows = [];
        const take = (one) => {
            if (one && one !== window && !windows.includes(one)) windows.push(one);
        };
        const framesOf = (one) => {
            try {
                return Array.from({ length: one.length }, (_, i) => one[i]);
            } catch {
                return [];
            }
        };
        for (const above of [window.parent, window.top]) {
            take(above);
            for (const frame of framesOf(above)) {
                take(frame);
                framesOf(frame).forEach(take);
            }
        }
        let sent = 0;
        for (const one of windows) {
            try {
                one.postMessage(message, "*");
                sent += 1;
            } catch {
                // (A window that takes no message from here: not counted.)
            }
        }
        say("add", "sent", `This page sent its own "add" to ${sent} windows of this tab.`, host, { host, sent: String(sent) });
    });

    for (const id of ["ask", "ask-later", "ask-list", "request", "own", "add"]) $(id).disabled = false;
    document.documentElement.dataset.ready = "1";
};

// At its own address there is nothing to use: the tab goes to Home with this app open.
if (!onlyInHome()) void start();
