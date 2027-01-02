// HOME · THE MOCK'S STATES FOR STORED ACTIONS THAT AN APP'S PAGE HAS SHOWN (launcher-mock.tsx): Home's rows under the
// page that asked, by Home's own rule (show-rows.ts), Home's own mount (show-rows-mount.ts) and Home's own style
// sheet. What is the mock's and not Home's:
//   - THE PAGE THAT ASKED: a stand-in in the stage's front frame, "Proposal 7" of a sample app, with a press of its
//     own. Home's number for that page is 1. In the state "two" a second sample app's page asked as well, "Budget
//     12", Home's number 2: one of the two is in front, and the other is kept as it was left.
//   - AN OWNER'S PAGE in a row's frame: a stand-in handed over in place of an address, in its own colours. It says
//     hello by itself, with the word Home posts at its load and the path Home started, and says how tall it is.
//     In the states "loading" and "two" it says nothing until the strip's press, and then asks Home for the word.
//   - THE ORIGINS: names the mock made up (nothing here is served). What a frame's window says is handed to Home's
//     mount as said by the made-up origin of that frame's owner; after the strip's press "Hello from elsewhere", the
//     next hello as said by an origin that is no sample app's.
//   - THE CLOCK: a number that stands still, until "Later" puts it forward by Home's two seconds.
//   - WHAT HOME KNOWS (what-goes.ts `Known`): written out here for the sample apps (`known`), and changed by three
//     of the strip's presses: two of them tell the mount that it changed, and one tells nobody.
//   - THE STRIP'S PRESSES (each state's strip has its own: `STRIP`; a press of the strip with the mouse leaves the
//     keyboard where it is: each stands for what comes with no press of the person's):
//       "Show again"           the page that asked shows the same stored actions again
//       "Later"                two seconds pass
//       "Page says hello"      the silent owner's page speaks
//       "Wait runs out"        Home's wait for a frame's hello runs out
//       "Show nothing"         the page that asked shows no stored action
//       "Page goes"            the page that asked is gone
//       "Page says 200 tall"   each owner's page says that it is 200 tall (Home cannot measure another app's page:
//                              its frame is made as tall as the page says)
//       "Other page in front"  the page at the back comes to the front
//       "Hello from elsewhere" each owner's page says its hello, with the word it was posted, and the mock hands it
//                              to Home's mount as said by a document of another origin
//       "An app is removed"    the first sample app whose page opens is no longer one of the person's apps
//       "It can be checked now" Home can check the app it could not: it is one of the network's own pages
//       "The show is over"     the show of the page that asked is over, on the channel it came on
//       "Removed, nobody told" the second sample app whose page opens is no longer one of the person's apps, and
//                              Home's mount is NOT told: its rows stay as they were drawn until it next asks what
//                              Home knows (at a press of a row, at a show that comes, or when it is told of a
//                              change). AT A PRESS THE RULE RULES THE ROW PRESSED AND THE ROW CLOSED FOR IT, NO
//                              OTHER: a second row of that app would still be a button after that press. The
//                              state with this press has one row of that app
//       "One fewer"            the page that asked shows the same stored actions again without the first: each of
//                              the others stands one place before where it stood
// Noted on the page (`data-shows`), for whoever counts: the frames the mount made and has not taken away; the origin
// each word of a load was posted for; how many hellos were handed over as said by another origin.
//
// THE STATES (a fragment of the address; each also with `-long`: long accounts, a long name, the greatest ticket,
// and an owner's page taller than a row's frame may be):
//   #show-one       one stored action, whose owner's page opens: open from the start
//   #show-three     three: one that opens, one whose owner does not say, one whose owner Home cannot name
//   #show-mixed     four: two that open, one of an app that is not the person's, one of an app Home could not check
//   #show-loading   one, open, its owner's page silent
//   #show-sixteen   sixteen that open
//   #show-two       two pages have shown: the one in front, sixteen that open; the one at the back, twelve that
//                   open; every owner's page silent
import { ASK_AGAIN_MS } from "./arrive";
import type { RowRead, ShowCame, ShowFrame } from "./show-rows";
import { mountShowRows } from "./show-rows-mount";
import { WORD_BYTES, wordOf } from "./slot";
import type { Known } from "./what-goes";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];
type Mark = (account: string, label: string, cls?: string) => Node;

/** The sample apps of a state: the one whose page asks; in the state "two", another whose page asks as well; two whose pages open; one that does not say what its stored actions are; one that is not the person's; one Home could not check. */
type Cast = { asker: string; also: string; first: string; second: string; quiet: string; other: string; unchecked: string };
const SHORT: Cast = { asker: "proposals", also: "budgets", first: "accounts", second: "tokens", quiet: "ipfs", other: "polls", unchecked: "calendar" };
// (An owner comes out of a record as its account's number, and a number spells only a name whose code fits it: the
// owners are long names that a number still spells. The two whose pages ask are named by their pages.)
const LONG: Cast = { asker: "tool-library-cooperative", also: "village-hall-committee-4", first: "lathe-lessons", second: "market-stalls", quiet: "the-toolshed", other: "member-roster", unchecked: "seed-sharers" };
/** The sample apps of the short states and of the long ones, for the case that holds each owner to what a record can name. */
export const SAMPLE_CASTS = [SHORT, LONG];
/** What each app's listing calls it. */
const NAMES: Record<string, string> = {
    proposals: "Proposals",
    budgets: "Budgets",
    accounts: "Accounts",
    tokens: "Wallet",
    ipfs: "Files",
    polls: "Polls",
    calendar: "Calendar",
    [LONG.asker]: "Tool Library Co-operative",
    [LONG.also]: "Village Hall Committee",
    [LONG.first]: "Community Workshop Bench, Lathe and Kiln Booking Desk for Members and Their Guests",
    [LONG.second]: "Saturday Market",
    [LONG.quiet]: "Tool Shed",
};
/** Home's numbers for the page that asked and for the second one of the state "two". A page's show comes on a channel of its own. */
const PAGE = 1;
const ALSO = 2;
/** How tall an owner's page says it is at the strip's press (px): a height that no stand-in has by itself. */
const SAID_TALL = 200;
const PRESSES: [id: string, label: string][] = [
    ["mock-show-again", "Show again"],
    ["mock-show-later", "Later"],
    ["mock-show-hello", "Page says hello"],
    ["mock-show-wait", "Wait runs out"],
    ["mock-show-nothing", "Show nothing"],
    ["mock-show-goes", "Page goes"],
    ["mock-show-tall", `Page says ${SAID_TALL} tall`],
    ["mock-show-other", "Other page in front"],
    ["mock-show-elsewhere", "Hello from elsewhere"],
    ["mock-show-removed", "An app is removed"],
    ["mock-show-checked", "It can be checked now"],
    ["mock-show-over", "The show is over"],
    ["mock-show-untold", "Removed, nobody told"],
    ["mock-show-fewer", "One fewer"],
];
/**
 * THE STRIP OF EACH STATE: a state with one page that asked has the first six presses; the others are in the states
 * they are for. "mixed" has the last five and none of the six: a phone's strip has two lines.
 */
const ONE_PAGE = ["mock-show-again", "mock-show-later", "mock-show-hello", "mock-show-wait", "mock-show-nothing", "mock-show-goes"];
const STRIP: Record<string, string[]> = {
    one: ONE_PAGE,
    three: ONE_PAGE,
    mixed: ["mock-show-removed", "mock-show-checked", "mock-show-over", "mock-show-untold", "mock-show-fewer"],
    loading: [...ONE_PAGE, "mock-show-elsewhere"],
    sixteen: [...ONE_PAGE, "mock-show-tall"],
    two: ["mock-show-hello", "mock-show-tall", "mock-show-other"],
};
const originOf = (app: string) => `https://${app}.mock.example`;
/** An origin that is no sample app's. */
const ELSEWHERE = "https://elsewhere.mock.example";

/** The stand-in for a page that asked: a sample app's own page under `heading`, in its own colours, with a press of its own. */
const asking = (heading: string): string => `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="color-scheme" content="light dark">
<style>
body { margin: 0; padding: 24px; font: 15px/1.45 system-ui, sans-serif; background: #fbf6ec; color: #2b2417; }
h1 { margin: 0 0 6px; font-size: 22px; }
p { margin: 0 0 14px; }
button { min-height: 44px; padding: 0 18px; border: 0; border-radius: 10px; background: #8a5a12; color: #fff; font: inherit; }
@media (prefers-color-scheme: dark) { body { background: #1d1a14; color: #efe8da; } button { background: #e2b163; color: #1d1a14; } }
</style>
<h1>${heading}</h1>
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
let word;
const hello = () => up({ type: "hello", word, path: ${JSON.stringify(made.path)} });
addEventListener("message", (event) => {
    if (event.source !== parent || !event.data) return;
    // (The mock's own word to a silent page: it starts now, and asks for the word of its load.)
    if (event.data.mock === "speak") { speaks = true; return up({ type: "ask-word" }); }
    // (The mock's own word to any page: it says its hello now, with the word it was posted.)
    if (event.data.mock === "hello") return hello();
    // (The mock's own word to any page: it says a height that is the mock's, whatever is drawn in it.)
    if (event.data.mock === "tall") return up({ type: "height", height: event.data.height });
    if (event.data.dock !== 1) return;
    if (event.data.type === "word") { word = event.data.word; if (speaks) { hello(); tall(); } }
    if (event.data.type === "hello") document.documentElement.dataset.answered = "1";
});
document.getElementById("more").addEventListener("click", () => { document.getElementById("key").hidden = false; tall(); });
</script>`;

let rows: ReturnType<typeof mountShowRows> | undefined;
/** The stand-ins for the pages that asked, while they are there, by Home's number for each; and which of them is in front. */
const askers = new Map<number, HTMLIFrameElement>();
let front: number | undefined;
/** The frames Home's mount made and has not taken away, each with what it is for. */
const started = new Map<HTMLIFrameElement, ShowFrame>();
/** Home's waits that have not run out. */
const waits: (() => void)[] = [];
let clock = 1_000_000;
/** The state that is up: its apps, whether an owner's page is silent, whether it is tall. */
let up: { cast: Cast; silent: boolean; tall: boolean } | undefined;
/** What the mock notes of a state: the origin each word of a load was posted for, in order; how many hellos were handed over as said by `ELSEWHERE`. */
let told: { posted: string[]; elsewhere: number } = { posted: [], elsewhere: 0 };
/** The strip's press was made: the next hello of a frame is handed over as said by `ELSEWHERE`. */
let fromElsewhere = false;
/** What the strip's presses changed of what Home knows, in the state that is up: the first app whose page opens was removed; the app Home could not check was checked; the second app whose page opens was removed, with nobody told. */
let changed = { removed: false, checked: false, untold: false };
/**
 * WHAT HOME KNOWS, in the sample (what-goes.ts `Known`): the person's apps are the two whose pages open, each of
 * them until it is removed; the accounts service has answered, and the account in use has no auth service of its
 * own; no role is in use; of one app the chain has not said where its account stands, and once it is checked that
 * app is one of the network's own pages; no other app is.
 */
const known = (): Known => ({
    inDock: (app) => (app === up?.cast.first && !changed.removed) || (app === up?.cast.second && !changed.untold),
    sessionAuth: { answer: undefined },
    stack: { inUse: false, confirmed: false, auth: [] },
    networksOwn: (app) => (app !== up?.cast.unchecked ? false : changed.checked ? true : undefined),
});

const note = () => {
    document.documentElement.dataset.shows = JSON.stringify({ frames: [...started.values()].map((made) => `${made.app} ${made.ticket}`), ...told });
};

/**
 * The mock's state for the fragment `hash`: the page that asked with Home's rows under it, and the strip's presses.
 * The app whose page is in front, for the bar (`inFront` is told when a press brings another page to the front);
 * undefined for a fragment that names no such state: all of that is taken away.
 */
export const showRowsState = (hash: string, el: El, mark: Mark, inFront: (app: { app: string; name: string }) => void): { app: string; name: string } | undefined => {
    const state = /^#show-(one|three|mixed|loading|sixteen|two)(-long)?$/.exec(hash);
    const stage = document.getElementById("stage");
    // (The same state however the page was left: nothing of a state before.)
    for (const [id] of PRESSES) document.getElementById(id)?.remove();
    for (const frame of askers.values()) frame.remove();
    askers.clear();
    front = undefined;
    waits.length = 0;
    told = { posted: [], elsewhere: 0 };
    fromElsewhere = false;
    changed = { removed: false, checked: false, untold: false };
    rows?.clear();
    delete document.body.dataset.mockShows;
    if (!state || !stage) return undefined;
    const cast = state[2] ? LONG : SHORT;
    up = { cast, silent: state[1] === "loading" || state[1] === "two", tall: !!state[2] };
    if (!rows) {
        // (The rows' element is made here, in the stage: Home's own page has none.)
        const on = stage.appendChild(el("div", { id: "shows", hidden: "" }));
        rows = mountShowRows({
            on,
            el,
            mark: (app) => mark(app, NAMES[app] ?? app),
            name: (app) => NAMES[app] ?? "",
            listRead: () => true,
            known,
            now: () => clock,
            front: () => front,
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
            // (A stand-in's document is of no origin that can be named: it is posted to whatever is in the frame, and
            // the origin Home's mount posted it for is noted.)
            post: (frame, said, origin) => {
                told.posted.push(origin);
                note();
                frame.contentWindow?.postMessage(said, "*");
            },
            wait: (over) => void waits.push(over),
            hello: (frame) => frame.contentWindow?.postMessage({ dock: 1, type: "hello", supervisor: true, shown: true }, "*"),
            tall: (px) => stage.style.setProperty("--shows-h", `${px}px`),
        });
        // (What a stand-in's window says, as said by the made-up origin of its owner; after the strip's press, its
        // next hello as said by another origin.)
        window.addEventListener("message", (event) => {
            for (const [frame, made] of started) {
                if (frame.contentWindow !== event.source) continue;
                const other = fromElsewhere && event.data?.type === "hello";
                rows?.heard(frame, other ? ELSEWHERE : originOf(made.app), event.data);
                if (!other) continue;
                fromElsewhere = false;
                told.elsewhere++;
                note();
            }
        });
        // (The window is another size: the rows are measured again.)
        window.addEventListener("resize", () => rows?.draw());
    }
    const ticket = (n: number) => (state[2] && n === 1 ? 18446744073709551615n : BigInt(n));
    const row = (n: number, app: string, says = true): RowRead => ({ ticket: ticket(n), app, says });
    /** `count` that open, the first of them with the ticket `from`. */
    const many = (from: number, count: number) => Array.from({ length: count }, (_, i) => row(from + i, i % 2 ? cast.second : cast.first));
    /** What the page that asked shows, by the state. */
    const shown: Record<string, RowRead[]> = {
        one: [row(1, cast.first)],
        three: [row(1, cast.first), row(2, cast.quiet, false), row(3, "")],
        mixed: [row(1, cast.first), row(2, cast.second), row(3, cast.other), row(4, cast.unchecked)],
        loading: [row(1, cast.first)],
        sixteen: many(1, 16),
        two: many(1, 12),
    };
    const appOf = (page: number) => (page === PAGE ? cast.asker : cast.also);
    const named = (page: number) => ({ app: appOf(page), name: NAMES[appOf(page)] });
    const channelOf = (page: number) => `asker:${page}:main`;
    const show = (page: number, some: RowRead[]): ShowCame => ({ page, app: appOf(page), channel: channelOf(page), rows: some });
    const toFront = (page: number) => {
        front = page;
        for (const [n, frame] of askers) frame.classList.toggle("on", n === page);
    };
    /** The stand-in for a page that asks is put up under Home's number `page`, in front. */
    const put = (page: number, heading: string) => {
        askers.set(page, stage.insertBefore(el("iframe", { title: NAMES[appOf(page)], srcdoc: asking(heading) }), document.getElementById("shows")));
        toFront(page);
    };
    put(PAGE, "Proposal 7");
    document.body.dataset.mockShows = "1";
    rows.came(show(PAGE, shown[state[1]]));
    if (state[1] === "two") {
        // (The first page showed while it was in front. Then the other came to the front, and showed.)
        put(ALSO, "Budget 12");
        rows.came(show(ALSO, many(13, 16)));
    }
    const does: Record<string, () => void> = {
        "mock-show-again": () => rows?.came(show(PAGE, shown[state[1]])),
        "mock-show-later": () => void (clock += ASK_AGAIN_MS),
        "mock-show-hello": () => {
            for (const frame of started.keys()) frame.contentWindow?.postMessage({ mock: "speak" }, "*");
        },
        "mock-show-wait": () => {
            for (const over of waits.splice(0)) over();
        },
        "mock-show-nothing": () => rows?.came(show(PAGE, [])),
        "mock-show-goes": () => {
            askers.get(PAGE)?.remove();
            askers.delete(PAGE);
            front = undefined;
            rows?.gone(PAGE);
        },
        "mock-show-tall": () => {
            for (const frame of started.keys()) frame.contentWindow?.postMessage({ mock: "tall", height: SAID_TALL }, "*");
        },
        "mock-show-other": () => {
            const next = front === PAGE ? ALSO : PAGE;
            toFront(next);
            rows?.draw();
            inFront(named(next));
        },
        "mock-show-elsewhere": () => {
            fromElsewhere = started.size > 0;
            for (const frame of started.keys()) frame.contentWindow?.postMessage({ mock: "hello" }, "*");
        },
        "mock-show-removed": () => {
            changed.removed = true;
            rows?.ruled();
        },
        "mock-show-checked": () => {
            changed.checked = true;
            rows?.ruled();
        },
        "mock-show-over": () => rows?.over(PAGE, channelOf(PAGE)),
        // (What Home knows is another thing now, and the mount is not told: it hears of it when it next asks.)
        "mock-show-untold": () => void (changed.untold = true),
        "mock-show-fewer": () => rows?.came(show(PAGE, shown[state[1]].slice(1))),
    };
    const strip = document.getElementById("mock-foot");
    const before = strip?.querySelector(".grow") ?? null;
    for (const [id, label] of PRESSES) {
        if (!STRIP[state[1]].includes(id)) continue;
        const press = el("button", { id, class: "mock-show", type: "button" }, label);
        // (A press of the strip stands for what comes with no press of the person's: it leaves the keyboard where it is.)
        press.addEventListener("mousedown", (event) => event.preventDefault());
        press.addEventListener("click", does[id]);
        strip?.insertBefore(press, before);
    }
    return named(state[1] === "two" ? ALSO : PAGE);
};
