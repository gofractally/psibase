// HOME · THE MOCK'S STATES FOR STORED ACTIONS THAT AN APP'S PAGE HAS SHOWN (launcher-mock.tsx): Home's rows under the
// page that asked, by Home's own rule (show-rows.ts), Home's own mount (show-rows-mount.ts) and Home's own style
// sheet. What is the mock's and not Home's:
//   - THE PAGE THAT ASKED: a stand-in in the stage's front frame, "Proposal 7" of a sample app, with a press of its
//     own. Home's number for that page is 1.
//   - AN OWNER'S PAGE in a row's frame: a stand-in handed over in place of an address, in its own colours. It says
//     hello by itself, with the word Home posts at its load and the path Home started, and says how tall it is.
//     In the state "loading" it says nothing until the strip's press, and then asks Home for the word.
//   - THE ORIGINS: names the mock made up (nothing here is served). What a frame's window says is handed to Home's
//     mount as said by the made-up origin of that frame's owner.
//   - THE CLOCK: a number that stands still, until "Later" puts it forward by Home's two seconds.
//   - WHAT HOME KNOWS OF AN OWNER: written out here for each sample app.
//   - THE STRIP'S PRESSES:
//       "Show again"       the page that asked shows the same stored actions again
//       "Later"            two seconds pass
//       "Page says hello"  the silent owner's page speaks
//       "Wait runs out"    Home's wait for a frame's hello runs out
//       "Show nothing"     the page that asked shows no stored action
//       "Page goes"        the page that asked is gone
// What the mount was told of frames is noted on the page (`data-shows`), for whoever counts.
//
// THE STATES (a fragment of the address; each also with `-long`: the longest accounts there are, a long name, the
// greatest ticket, and an owner's page taller than a row's frame may be):
//   #show-one       one stored action, whose owner's page opens: open from the start
//   #show-three     three: one that opens, one whose owner does not say, one whose owner Home cannot name
//   #show-mixed     four: two that open, one of an app that is not the person's, one of an app Home could not check
//   #show-loading   one, open, its owner's page silent
//   #show-sixteen   sixteen that open
import { ASK_AGAIN_MS } from "./arrive";
import type { Knows, RowRead, ShowCame, ShowFrame } from "./show-rows";
import { mountShowRows } from "./show-rows-mount";
import { WORD_BYTES, wordOf } from "./slot";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];
type Mark = (account: string, label: string, cls?: string) => Node;

/** The sample apps of a state: the one whose page asks; two whose pages open; one that does not say what its stored actions are; one that is not the person's; one Home could not check. */
type Cast = { asker: string; first: string; second: string; quiet: string; other: string; unchecked: string };
const SHORT: Cast = { asker: "proposals", first: "accounts", second: "tokens", quiet: "ipfs", other: "polls", unchecked: "calendar" };
// (Each 24 characters: the longest account there is.)
const LONG: Cast = { asker: "tool-library-cooperative", first: "community-workshop-desk2", second: "saturday-morning-market1", quiet: "neighbourhood-tool-shed9", other: "members-and-volunteers-7", unchecked: "allotment-seed-exchange3" };
/** What each app's listing calls it. */
const NAMES: Record<string, string> = {
    proposals: "Proposals",
    accounts: "Accounts",
    tokens: "Wallet",
    ipfs: "Files",
    polls: "Polls",
    calendar: "Calendar",
    [LONG.asker]: "Tool Library Co-operative",
    [LONG.first]: "Community Workshop Bench, Lathe and Kiln Booking Desk for Members and Their Guests",
    [LONG.second]: "Saturday Market",
    [LONG.quiet]: "Tool Shed",
};
/** Home's number for the page that asked, and the channel its show came on. */
const PAGE = 1;
const CHANNEL = "asker:1:main";
const PRESSES: [id: string, label: string][] = [
    ["mock-show-again", "Show again"],
    ["mock-show-later", "Later"],
    ["mock-show-hello", "Page says hello"],
    ["mock-show-wait", "Wait runs out"],
    ["mock-show-nothing", "Show nothing"],
    ["mock-show-goes", "Page goes"],
];
const originOf = (app: string) => `https://${app}.mock.example`;
/** What Home knows of an owner, in the sample: it may frame the two whose pages open; of one a question is still open; it may frame no other. */
const knowsOf = (cast: Cast | undefined, app: string): Knows => (app === cast?.first || app === cast?.second ? "may" : app === cast?.unchecked ? "not-known" : "may-not");

/** The stand-in for the page that asked: a sample app's own page, in its own colours, with a press of its own. */
const ASKING = `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="color-scheme" content="light dark">
<style>
body { margin: 0; padding: 24px; font: 15px/1.45 system-ui, sans-serif; background: #fbf6ec; color: #2b2417; }
h1 { margin: 0 0 6px; font-size: 22px; }
p { margin: 0 0 14px; }
button { min-height: 44px; padding: 0 18px; border: 0; border-radius: 10px; background: #8a5a12; color: #fff; font: inherit; }
@media (prefers-color-scheme: dark) { body { background: #1d1a14; color: #efe8da; } button { background: #e2b163; color: #1d1a14; } }
</style>
<h1>Proposal 7</h1>
<p id="said">Waiting for 2 more approvals.</p>
<button id="approve" type="button">Approve</button>
<script>
document.getElementById("approve").addEventListener("click", () => { document.getElementById("said").textContent = "You approved. Waiting for 1 more approval."; });
</script>`;

/**
 * The stand-in for an owner's page that shows one stored action, as that app would draw it (its own words, its own
 * colours). Its hello says the path Home started, and it draws the ticket of that path (a page of the owner's reads
 * both from its own address). `silent`: it says nothing until the mock tells it to speak. `tall`: it is taller than
 * a row's frame may be.
 */
const ownerPage = (made: ShowFrame, silent: boolean, tall: boolean): string => `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="color-scheme" content="light dark">
<style>
body { margin: 0; padding: 16px 18px; font: 15px/1.45 system-ui, sans-serif; background: #eef6f1; color: #13251b; }
h1 { margin: 0 0 6px; font-size: 18px; }
p { margin: 0 0 12px; overflow-wrap: anywhere; }
button { min-height: 44px; margin: 0 0 12px; padding: 0 16px; border: 1px solid #1f6b43; border-radius: 10px; background: none; color: #1f6b43; font: inherit; }
@media (prefers-color-scheme: dark) { body { background: #12201a; color: #e1efe7; } button { border-color: #7fd0a4; color: #7fd0a4; } }
</style>
<h1>Replace the sign-in key</h1>
<p>The key that signs in as @${made.app} is replaced by a new one. Stored action <span id="for">${new URLSearchParams(made.path.split("?")[1]).get("ticket") ?? ""}</span>.</p>
<button id="more" type="button">Show the new key</button>
<p id="key" hidden>New key ends in 7e52 a8d4.</p>
${tall ? Array.from({ length: 14 }, (_, i) => `<p>Device ${i + 1} keeps working until it next signs in.</p>`).join("\n") : ""}
<script>
const up = (said) => parent.postMessage({ dock: 1, ...said }, "*");
const tall = () => up({ type: "height", height: document.documentElement.scrollHeight });
let speaks = ${silent ? "false" : "true"};
addEventListener("message", (event) => {
    if (event.source !== parent || !event.data) return;
    // (The mock's own word to a silent page: it starts now, and asks for the word of its load.)
    if (event.data.mock === "speak") { speaks = true; return up({ type: "ask-word" }); }
    if (event.data.dock !== 1) return;
    if (event.data.type === "word" && speaks) { up({ type: "hello", word: event.data.word, path: ${JSON.stringify(made.path)} }); tall(); }
    if (event.data.type === "hello") document.documentElement.dataset.answered = "1";
});
document.getElementById("more").addEventListener("click", () => { document.getElementById("key").hidden = false; tall(); });
</script>`;

let rows: ReturnType<typeof mountShowRows> | undefined;
/** The stand-in for the page that asked, while it is there. */
let asker: HTMLIFrameElement | undefined;
/** The frames Home's mount made and has not taken away, each with what it is for. */
const started = new Map<HTMLIFrameElement, ShowFrame>();
/** Home's waits that have not run out. */
const waits: (() => void)[] = [];
let clock = 1_000_000;
/** The state that is up: its apps, whether an owner's page is silent, whether it is tall. */
let up: { cast: Cast; silent: boolean; tall: boolean } | undefined;

const note = () => {
    document.documentElement.dataset.shows = JSON.stringify({ frames: [...started.values()].map((made) => `${made.app} ${made.ticket}`) });
};

/** The mock's state for the fragment `hash`: the page that asked with Home's rows under it, and the strip's presses. The app whose page asks, for the bar; undefined for a fragment that names no such state: all of that is taken away. */
export const showRowsState = (hash: string, el: El, mark: Mark): { app: string; name: string } | undefined => {
    const state = /^#show-(one|three|mixed|loading|sixteen)(-long)?$/.exec(hash);
    const stage = document.getElementById("stage");
    // (The same state however the page was left: nothing of a state before.)
    for (const [id] of PRESSES) document.getElementById(id)?.remove();
    asker?.remove();
    asker = undefined;
    waits.length = 0;
    rows?.clear();
    delete document.body.dataset.mockShows;
    if (!state || !stage) return undefined;
    const cast = state[2] ? LONG : SHORT;
    up = { cast, silent: state[1] === "loading", tall: !!state[2] };
    if (!rows) {
        // (Home's page has the rows' element in its markup, in the stage.)
        const on = stage.appendChild(el("div", { id: "shows", hidden: "" }));
        rows = mountShowRows({
            on,
            el,
            mark: (app) => mark(app, NAMES[app] ?? app),
            name: (app) => NAMES[app] ?? "",
            knows: (app) => knowsOf(up?.cast, app),
            now: () => clock,
            front: () => (asker ? PAGE : undefined),
            origin: originOf,
            word: () => wordOf(crypto.getRandomValues(new Uint8Array(WORD_BYTES))),
            start: (frame, made) => {
                frame.srcdoc = ownerPage(made, !!up?.silent, !!up?.tall);
                started.set(frame, made);
                note();
            },
            gone: (frame) => {
                started.delete(frame);
                note();
            },
            // (A stand-in's document is of no origin that can be named: it is posted to whatever is in the frame.)
            post: (frame, said) => frame.contentWindow?.postMessage(said, "*"),
            wait: (over) => void waits.push(over),
            hello: (frame) => frame.contentWindow?.postMessage({ dock: 1, type: "hello", supervisor: true, shown: true }, "*"),
            tall: (px) => stage.style.setProperty("--shows-h", `${px}px`),
        });
        // (What a stand-in's window says, as said by the made-up origin of its owner.)
        window.addEventListener("message", (event) => {
            for (const [frame, made] of started) if (frame.contentWindow === event.source) rows?.heard(frame, originOf(made.app), event.data);
        });
        // (The window is another size: the rows are measured again.)
        window.addEventListener("resize", () => rows?.draw());
    }
    const ticket = (n: number) => (state[2] && n === 1 ? 18446744073709551615n : BigInt(n));
    const row = (n: number, app: string, says = true): RowRead => ({ ticket: ticket(n), app, says });
    const shown: Record<string, RowRead[]> = {
        one: [row(1, cast.first)],
        three: [row(1, cast.first), row(2, cast.quiet, false), row(3, "")],
        mixed: [row(1, cast.first), row(2, cast.second), row(3, cast.other), row(4, cast.unchecked)],
        loading: [row(1, cast.first)],
        sixteen: Array.from({ length: 16 }, (_, i) => row(i + 1, i % 2 ? cast.second : cast.first)),
    };
    const show = (some: RowRead[]): ShowCame => ({ page: PAGE, app: cast.asker, channel: CHANNEL, rows: some });
    asker = el("iframe", { class: "on", title: NAMES[cast.asker], srcdoc: ASKING });
    stage.insertBefore(asker, document.getElementById("shows"));
    document.body.dataset.mockShows = "1";
    rows.came(show(shown[state[1]]));
    const does: Record<string, () => void> = {
        "mock-show-again": () => rows?.came(show(shown[state[1]])),
        "mock-show-later": () => void (clock += ASK_AGAIN_MS),
        "mock-show-hello": () => {
            for (const frame of started.keys()) frame.contentWindow?.postMessage({ mock: "speak" }, "*");
        },
        "mock-show-wait": () => {
            for (const over of waits.splice(0)) over();
        },
        "mock-show-nothing": () => rows?.came(show([])),
        "mock-show-goes": () => {
            asker?.remove();
            asker = undefined;
            rows?.gone(PAGE);
        },
    };
    const strip = document.getElementById("mock-foot");
    const before = strip?.querySelector(".grow") ?? null;
    for (const [id, label] of PRESSES) {
        const press = el("button", { id, class: "mock-show", type: "button" }, label);
        press.addEventListener("click", does[id]);
        strip?.insertBefore(press, before);
    }
    return { app: cast.asker, name: NAMES[cast.asker] };
};
