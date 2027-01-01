// HOME'S ROWS FOR STORED ACTIONS THAT AN APP'S PAGE HAS SHOWN, WITH FAULTS PLANTED: which checks of the walk of the
// dummy-hooks page (show-rows-mock.mjs) does each fault turn red, and is there a fault for every check? How it is
// run, and what it says: mock-faults.mjs. A fault's name begins with where it is planted ("style:", "mount:",
// "rule:", "mock:"), so that a part of the list is run by that word.
//
//   node e2e/show-rows-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** Home's style sheet, the mount, the rule, and the dummy-hooks page's states. */
const DOCK = "src/dock.css";
const MOUNT = "src/show-rows-mount.ts";
const RULE = "src/show-rows.ts";
const MOCK = "src/show-rows-mock.ts";

/** The style sheet's lines. */
const FRONT = "#stage > iframe.on { height: calc(100% - var(--shows-h, 0px)); }";
const LISTS = ".shows-of { min-height: 0; overflow-y: auto; overscroll-behavior: contain; }";
const PALE_WORDS = `.show-row[data-at=""] .show-line { color: var(--dim); }`;
const PALE_MARK = `.show-row[data-at=""] .mark { opacity: .6; }`;
const WORDS = ".show-words { flex: 1; min-width: 0; overflow-wrap: anywhere; }";
const LINE = ".show-line { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 44px;";
const MOVES = "animation: show-wait 1.1s ease-in-out infinite alternate;";
const REDUCED = "@media (prefers-reduced-motion: reduce) { .show-wait i { animation: none; } .show-turn { transition: none; } }";
const WAITING = `.show-row[data-at="waiting"] > .show-page { height: 0 !important; margin: 0; border: 0; visibility: hidden; }`;
const EMPTY = ".show-under:empty { padding: 0; }";
/** The mount's lines. */
const MARK = "const inside = [row.app ? deps.mark(row.app) : ";
const BUTTON = "const line = row.at ? el(";
const SANDBOX = `sandbox: "allow-scripts allow-same-origin allow-forms"`;
const INERT = `title: made.title, inert: "" }`;
const UNDER_LINE = "        row?.append(holder);\n";
const TAKEN = "            one.holder.remove();\n";
const TOLD = "            deps.gone(one.frame, one.made);\n";
const BAR = `bar.hidden = row.at !== "waiting";`;
const NO_WORDS = `const words = row.under ?? "";`;
const WRITTEN = "if (under.textContent !== words) under.textContent = words;";
const HIDDEN = "        on.hidden = ![...on.children].some((list) => !(list as HTMLElement).hidden);\n";
const MEASURED = "        deps.tall(on.hidden ? 0 : on.offsetHeight);\n";
const HEIGHT = "        if (what.tall !== undefined) one.holder.style.height = `${what.tall}px`;\n";
const PRESSES = `            one.frame.removeAttribute("inert");\n`;
const ANSWER = "            deps.hello(one.frame, one.made);\n";
const IN_SIGHT = "        if (row && list && bringsToSight(what, one.made.page, deps.front(), { was: one.placed, is: list.scrollTop })) list.scrollTop += row.getBoundingClientRect().top - list.getBoundingClientRect().top;\n";
/** The mount's part of a fault that is planted in two files: what is moved is the list that is shown, whichever page's list the row is in and wherever that list stands. */
const MOVES_SHOWN = [
    '        const inFront = on.querySelector(":scope > .shows-of:not([hidden])");\n',
    "        if (row && inFront && bringsToSight(what, one.made.page, deps.front(), { was: one.placed, is: one.placed })) inFront.scrollTop += row.getBoundingClientRect().top - inFront.getBoundingClientRect().top;\n",
].join("");
const PLACED = "        for (const one of fresh) one.placed = listOf(one)?.scrollTop ?? 0;\n";
const KEYS_GONE = "const to = keys && !keys.node.isConnected ? keysGoTo(";
const KEYS_PUT = "        if (keys && to !== undefined) (keys.list.children[to]?.firstElementChild as HTMLElement | null)?.focus({ preventScroll: true });\n";
const KEYS_STILL = "?.focus({ preventScroll: true });";
const KEYS_TICKET = "keys.at, keys.held, keys.ticket)";
const IN_FRONT = "list.hidden = shown.page !== front;";
const POSTED_FOR = `deps.post(one.frame, { dock: 1, type: "word", word: what.word }, deps.origin(one.made.app));`;
const HEARD_AS = "did(one, frameSaid(one.slot, origin, deps.origin(one.made.app), said));";
const HEARS = `closest("button.show-line")`;
const RULED = "            state = ruledAgain(state, knowing());\n";
const OVER = "            state = showOver(state, page, channel);\n";
const ELEMENT = "const key = elementOf(row);";
const BUSY = `if (row.at === "waiting") at.setAttribute("aria-busy", "true");`;
const BUSY_OVER = `else at.removeAttribute("aria-busy");`;
const REGION = `el("p", { class: "show-under", role: "status" })`;
const PRESS_KNOWS = `BigInt(row.dataset.ticket ?? ""), knowing());`;
/** The rule's lines. */
const PLACE = "place: (i: number, n: number): string => `Action ${i} of ${n}`,";
const BY_ITSELF = `const byItself = rows.length === 1 && rows[0].is === "opens" && now.inFront && !(last !== undefined && now.at - last < ASK_AGAIN_MS);`;
const OPENS_ONLY = `if (!shown || !row || row.is !== "opens") return state;`;
const OPENS = `const opens = !row.open && isOf(row, knows) === "opens";`;
const OTHERS = "const others = (one: Row): Row => (opens && one.open ? shut(one) : one);";
const BOUNDS = "Math.min(Math.max(Math.ceil(said), ROW_FRAME.least), ROW_FRAME.most)";
const TITLE = "title: (app: string): string => `@${app}'s own page: what this action does`,";
const TICKET = "ticket=${ticket.toString(10)}";
const IS = `return known === "may" ? "opens" : known === "not-known" ? "unchecked" : "not-yours";`;
const PATH = "path: showPath(row.ticket)";
const ONE_PLACE = "const place = rows.length > 1 ? ";
const WAIT_OVER = `withLoad(state, load, (open) => (open.at === "waiting" ? { ...open, at: "failed" } : open));`;
const NOTHING = "if (!show.rows.length) return { ...state, pages: others };";
const GONE = "export const pageGone = (state: ShowRows, page: number): ShowRows => ({ ...state, pages: state.pages.filter((one) => one.page !== page) });";
const FAILED_ROW = `line, at: "failed", under: ROW_WORDS.failed(row.app) };`;
const FAILED_WORDS = "failed: (app: string): string => `@${app} could not show this here.`,";
const ASKED_WORD = "return word === undefined ? { slot } : { slot, word };";
const MOVES_ROWS = "did.first === true && page === front && place.was === place.is;";
const KEYS_SAME = `    if (rows[at]?.at && (held === "line" || rows[at].ticket === ticket)) return at;\n`;
const KEYS_NEXT = `const next = held === "line" ? rows.findIndex((row, i) => i > at && !!row.at) : -1;`;
const STAYS_OPEN = "row.open && !frameGoes(row.app, now.known) ? row : ";
const CLOSED_THEN = "{ ...closed(row), is: isOf(row, knows) }";
const KIND = '${row.at ? "opens" : "opens nothing"}';
/** The dummy-hooks page's own lines. */
const RESIZE = `        window.addEventListener("resize", () => rows?.draw());\n`;
const LATER = `"mock-show-later": () => void (clock += ASK_AGAIN_MS),`;
const CLEAR = "    rows?.clear();\n";
const ASKER_OFF = "    for (const frame of askers.values()) frame.remove();\n";
const STATE = `    document.body.dataset.mockShows = "1";\n`;
const OWN_STRIP = "        if (!STRIP[state[1]].includes(id)) continue;\n";
const BAR_FIRST = `return named(state[1] === "two" ? ALSO : PAGE);`;
const BAR_TOLD = "            inFront(named(next));\n";
const DRAWN_AGAIN = "            toFront(next);\n            rows?.draw();\n";
const NOTED_ANEW = "    told = { posted: [], elsewhere: 0 };\n";
const KNOWN_ANEW = "    changed = { removed: false, checked: false, untold: false };\n";
const STRIP_KEYS = `        press.addEventListener("mousedown", (event) => event.preventDefault());\n`;

/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- the style sheet ----
    { name: "style: the frame in front keeps the whole stage: it does not end where the rows begin", file: DOCK, find: FRONT, put: "" },
    { name: "style: the rows hang below the stage's end", file: DOCK, find: "left: 0; right: 0; bottom: 0; max-height: 50%;", put: "left: 0; right: 0; bottom: -30px; max-height: 50%;" },
    { name: "style: the rows take the whole stage", file: DOCK, find: "bottom: 0; max-height: 50%;", put: "bottom: 0; height: 100%;" },
    { name: "style: the rows may take nine tenths of the stage", file: DOCK, find: "bottom: 0; max-height: 50%;", put: "bottom: 0; max-height: 90%;" },
    { name: "style: the rows do not scroll", file: DOCK, find: LISTS, put: LISTS.replace("overflow-y: auto", "overflow-y: hidden") },
    { name: "style: the rows' place is what scrolls, one place for every page's list", file: DOCK, find: LISTS, put: ".shows-of { flex: none; }\n#shows { overflow-y: auto; overscroll-behavior: contain; }" },
    { name: "style: a label does not wrap", file: DOCK, find: WORDS, put: ".show-words { flex: none; white-space: nowrap; }" },
    { name: "style: a row may be 28 tall", file: DOCK, find: LINE, put: LINE.replace("min-height: 44px", "min-height: 28px") },
    { name: "style: a row that opens nothing has the words of any other", file: DOCK, find: PALE_WORDS, put: "" },
    { name: "style: a row that opens nothing has the picture of any other", file: DOCK, find: PALE_MARK, put: "" },
    { name: "style: the paler rows' words are the colour of a line, too faint to read", file: DOCK, find: PALE_WORDS, put: PALE_WORDS.replace("var(--dim)", "var(--line)") },
    { name: "style: a page that has not said hello is drawn in its frame", file: DOCK, find: WAITING, put: "" },
    { name: "style: the bar's keyframes are misspelt: it does not move", file: DOCK, find: MOVES, put: MOVES.replace("show-wait 1.1s", "show-waits 1.1s") },
    { name: "style: reduced motion is not honoured: the bar moves all the same", file: DOCK, find: REDUCED, put: "" },
    { name: "style: the place of a sentence takes room while it is empty", file: DOCK, find: EMPTY, put: "" },
    // ---- the mount ----
    { name: "mount: every row's line is a button with a turn", file: MOUNT, find: BUTTON, put: "const line = row.ticket ? el(" },
    { name: "mount: an owner Home cannot name is given an app's picture", file: MOUNT, find: MARK, put: "const inside = [row.ticket ? deps.mark(row.app) : " },
    {
        name: "mount: a row that opens nothing takes a press (the mount hears a press on any line, and the rule opens any row)",
        file: MOUNT,
        find: HEARS,
        put: `closest(".show-line")`,
        also: [{ file: RULE, find: `${OPENS_ONLY}\n    ${OPENS}`, put: "if (!shown || !row) return state;\n    const opens = !row.open;" }],
    },
    { name: "mount: an owner's frame is put over its row's line", file: MOUNT, find: UNDER_LINE, put: "        row?.prepend(holder);\n" },
    { name: "mount: a frame is never made as tall as its page says", file: MOUNT, find: HEIGHT, put: "" },
    { name: "mount: the frame may move the whole tab", file: MOUNT, find: SANDBOX, put: `sandbox: "allow-scripts allow-same-origin allow-forms allow-top-navigation"` },
    { name: "mount: Home's answer to a hello is never said", file: MOUNT, find: ANSWER, put: "" },
    { name: "mount: a greeted page's frame stays without presses", file: MOUNT, find: PRESSES, put: "" },
    { name: "mount: a frame is made with presses and keys", file: MOUNT, find: INERT, put: "title: made.title }" },
    { name: "mount: a frame that is no row's any more stays in the document", file: MOUNT, find: TAKEN, put: "" },
    { name: "mount: what is around the rows is never told that a frame is gone", file: MOUNT, find: TOLD, put: "" },
    { name: "mount: no bar is drawn while a page is waited for", file: MOUNT, find: BAR, put: "bar.hidden = true;" },
    { name: "mount: the place of a sentence is hidden while it is empty", file: MOUNT, find: WRITTEN, put: `under.hidden = !words;\n                ${WRITTEN}` },
    { name: "mount: the words of a sentence come in a new element, not in the place that was there", file: MOUNT, find: WRITTEN, put: "if (under.textContent !== words) under.replaceWith(Object.assign(under.cloneNode(false), { textContent: words }));" },
    { name: "mount: a sentence is written again at every draw", file: MOUNT, find: WRITTEN, put: "under.textContent = words;" },
    { name: "mount: a sentence stays under its line when there is none to say", file: MOUNT, find: WRITTEN, put: "if (words && under.textContent !== words) under.textContent = words;" },
    { name: "mount: the rows' place is never hidden", file: MOUNT, find: HIDDEN, put: "        on.hidden = false;\n" },
    { name: "mount: how tall the rows are is never said", file: MOUNT, find: MEASURED, put: "" },
    { name: "mount: an opened row is not brought into sight", file: MOUNT, find: IN_SIGHT, put: "" },
    { name: "mount: how far a row's list is scrolled is not noted when the row is opened", file: MOUNT, find: PLACED, put: "" },
    { name: "mount: the rows of a page that is not in front are drawn too", file: MOUNT, find: IN_FRONT, put: "list.hidden = false;" },
    { name: "mount: a list that comes to the front again begins at its top", file: MOUNT, find: IN_FRONT, put: "const back = list.hidden;\n            list.hidden = shown.page !== front;\n            if (back && !list.hidden) list.scrollTop = 0;" },
    { name: "mount: the keyboard is put nowhere when what held it is taken out of the document", file: MOUNT, find: KEYS_PUT, put: "" },
    { name: "mount: the keyboard is put on a row's button at every draw, from an owner's page that stays too", file: MOUNT, find: KEYS_GONE, put: "const to = keys ? keysGoTo(" },
    { name: "mount: the browser is left to bring the button that takes the keyboard into sight: the list is moved to it", file: MOUNT, find: KEYS_STILL, put: "?.focus();" },
    // (The row that stands at that place now is then always the row the rule is asked about: an owner's page hands the keyboard to whichever row's button is there.)
    { name: "mount: the rule is handed the ticket of the row at the keyboard's place now, not of the row that held the keyboard", file: MOUNT, find: KEYS_TICKET, put: `keys.at, keys.held, BigInt((keys.list.children[keys.at] as HTMLElement | undefined)?.dataset.ticket ?? ""))` },
    { name: "mount: the word of a load is posted for any origin", file: MOUNT, find: POSTED_FOR, put: `deps.post(one.frame, { dock: 1, type: "word", word: what.word }, "*");` },
    { name: "mount: what a frame's window says is taken as said by its owner's origin, whoever said it", file: MOUNT, find: HEARD_AS, put: "did(one, frameSaid(one.slot, deps.origin(one.made.app), deps.origin(one.made.app), said));" },
    // (A row that opened when the mount last asked what Home knows then opens at a press, whatever Home knows now.)
    { name: "mount: a press is handed that Home may frame every owner, whatever Home knows at the press", file: MOUNT, find: PRESS_KNOWS, put: `BigInt(row.dataset.ticket ?? ""), { listRead: true, known: { ...deps.known(), inDock: () => true } });` },
    { name: "mount: told that what Home may frame changed, it does nothing", file: MOUNT, find: RULED, put: "" },
    { name: "mount: told that what Home may frame changed, it makes every row again: an open row's frame is out of the document", file: MOUNT, find: RULED, put: `${RULED}            on.replaceChildren();\n` },
    { name: "mount: told that a show is over, it does nothing", file: MOUNT, find: OVER, put: "" },
    { name: "mount: a row whose kind changes keeps its element: a button stays one, and what is none stays none", file: MOUNT, find: ELEMENT, put: "const key = `${row.ticket}:${row.app}`;" },
    { name: "mount: a row whose page is waited for is not marked busy", file: MOUNT, find: BUSY, put: `if (row.at === "busy") at.setAttribute("aria-busy", "true");` },
    { name: "mount: a row stays marked busy once its page is shown", file: MOUNT, find: BUSY_OVER, put: `else at.removeAttribute("aria-busied");` },
    { name: "mount: the sentence under a line stands in an element with no role", file: MOUNT, find: REGION, put: `el("p", { class: "show-under" })` },
    { name: "mount: a space stands in the place of a sentence while there is none", file: MOUNT, find: NO_WORDS, put: `const words = row.under ?? " ";` },
    {
        name: "mount: the words of a sentence are written while the row is still marked busy",
        file: MOUNT,
        find: BUSY_OVER,
        put: `else {\n                    const early = row.under ?? "";\n                    if (under.textContent !== early) under.textContent = early;\n                    at.removeAttribute("aria-busy");\n                }`,
    },
    // ---- the rule ----
    { name: "rule: a row's place counts from nought", file: RULE, find: PLACE, put: "place: (i: number, n: number): string => `Action ${i - 1} of ${n}`," },
    { name: "rule: a list of several is open at its first row from the start", file: RULE, find: BY_ITSELF, put: BY_ITSELF.replace("rows.length === 1", "rows.length >= 1") },
    { name: "rule: a list of one is never open from the start", file: RULE, find: BY_ITSELF, put: BY_ITSELF.replace("rows.length === 1", "rows.length === 0") },
    { name: "rule: the two-second rule is left out", file: RULE, find: BY_ITSELF, put: BY_ITSELF.replace(" && !(last !== undefined && now.at - last < ASK_AGAIN_MS)", "") },
    { name: "rule: exactly two seconds later is still a moment ago", file: RULE, find: BY_ITSELF, put: BY_ITSELF.replace("last < ASK_AGAIN_MS", "last <= ASK_AGAIN_MS") },
    { name: "rule: a list of one has a place", file: RULE, find: ONE_PLACE, put: "const place = rows.length > 0 ? " },
    { name: "rule: a press opens nothing", file: RULE, find: OPENS, put: "const opens = false;" },
    { name: "rule: a failed row pressed opens anew at once", file: RULE, find: OPENS, put: `const opens = (!row.open || row.open.at === "failed") && isOf(row, knows) === "opens";` },
    { name: "rule: a press does not close the other rows", file: RULE, find: OTHERS, put: "const others = (one: Row): Row => one;" },
    { name: "rule: a frame is as tall as its page says, with no most", file: RULE, find: BOUNDS, put: "Math.max(Math.ceil(said), ROW_FRAME.least)" },
    { name: "rule: the frame's title names no app", file: RULE, find: TITLE, put: `title: (app: string): string => (app ? "A page: what this action does" : ""),` },
    { name: "rule: a ticket goes through a number that rounds", file: RULE, find: TICKET, put: "ticket=${Number(ticket).toString(10)}" },
    { name: "rule: a row Home could not check is said to be not the person's", file: RULE, find: IS, put: `return known === "may" ? "opens" : "not-yours";` },
    { name: "rule: a row opens whatever Home may frame", file: RULE, find: IS, put: `return known ? "opens" : "opens";` },
    { name: "rule: every frame is started for the first row's stored action", file: RULE, find: PATH, put: "path: showPath(shown.rows[0].ticket)" },
    { name: "rule: Home's wait running out fails a page that is shown", file: RULE, find: WAIT_OVER, put: `withLoad(state, load, (open) => ({ ...open, at: "failed" }));` },
    { name: "rule: Home's wait running out changes nothing", file: RULE, find: WAIT_OVER, put: "withLoad(state, load, (open) => open);" },
    { name: "rule: a show of nothing leaves the rows", file: RULE, find: NOTHING, put: "if (!show.rows.length) return state;" },
    { name: "rule: the page that asked goes, and its rows stay", file: RULE, find: GONE, put: "export const pageGone = (state: ShowRows, page: number): ShowRows => (page ? state : state);" },
    { name: "rule: a row whose page failed is drawn closed", file: RULE, find: FAILED_ROW, put: `line, at: "closed", under: ROW_WORDS.failed(row.app) };` },
    { name: "rule: the sentence of a failed page names no app", file: RULE, find: FAILED_WORDS, put: `failed: (app: string): string => (app ? "It could not show this here." : ""),` },
    { name: "rule: a page that asks for the word of its load is given nothing", file: RULE, find: ASKED_WORD, put: "return word === undefined ? { slot } : { slot };" },
    // (A list that is not shown cannot be moved, so these two are planted in the mount as well: it moves the list that is shown.)
    { name: "rule: a page first shown moves the rows, whichever page is in front (and the mount moves the list that is shown)", file: RULE, find: MOVES_ROWS, put: "did.first === true && page > 0 && place.was === place.is;", also: [{ file: MOUNT, find: IN_SIGHT, put: MOVES_SHOWN }] },
    { name: "rule: a height that a page says moves the rows (and the mount moves the list that is shown)", file: RULE, find: MOVES_ROWS, put: "(did.first === true && page === front && place.was === place.is) || did.tall !== undefined;", also: [{ file: MOUNT, find: IN_SIGHT, put: MOVES_SHOWN }] },
    { name: "rule: a page first shown moves its list though the person scrolled on while it was waited for", file: RULE, find: MOVES_ROWS, put: "did.first === true && page === front && place.was >= 0;" },
    { name: "rule: the keyboard is not put on the row at the place that held it", file: RULE, find: KEYS_SAME, put: "" },
    { name: "rule: the keyboard goes to no other row when the row at the place that held it opens nothing now", file: RULE, find: KEYS_NEXT, put: "const next = -1;" },
    { name: "rule: the keyboard in an owner's page whose row opens nothing now goes to the next row that opens", file: RULE, find: KEYS_NEXT, put: "const next = rows.findIndex((row, i) => i > at && !!row.at);" },
    { name: "rule: what Home may frame changed, and every open row is closed", file: RULE, find: STAYS_OPEN, put: "row.open && !row.app ? row : " },
    { name: "rule: a row that stops opening keeps its opening: its frame is not taken", file: RULE, find: CLOSED_THEN, put: "{ ...row, is: isOf(row, knows) }" },
    { name: "rule: a row that is closed because its owner's frame goes is still one that opens", file: RULE, find: CLOSED_THEN, put: "{ ...closed(row), is: row.open ? row.is : isOf(row, knows) }" },
    { name: "rule: a row's element is another at each turn of the row: its frame leaves the document with the old one", file: RULE, find: KIND, put: '${row.at ?? "opens nothing"}' },
    // ---- the dummy-hooks page's own ----
    { name: "mock: the window's new size is not heard: the rows are not measured again", file: MOCK, find: RESIZE, put: "" },
    { name: "mock: \"Later\" is a millisecond short of two seconds", file: MOCK, find: LATER, put: `"mock-show-later": () => void (clock += ASK_AGAIN_MS - 1),` },
    { name: "mock: a state keeps what the state before drew", file: MOCK, find: CLEAR, put: "" },
    { name: "mock: the stand-in for the page that asked is left in the stage", file: MOCK, find: ASKER_OFF, put: "" },
    { name: "mock: every press is in every state's strip", file: MOCK, find: OWN_STRIP, put: "" },
    { name: "mock: the bar names the first page's app, whichever page is in front", file: MOCK, find: BAR_FIRST, put: "return named(PAGE);" },
    { name: "mock: the bar is not told that another page is in front", file: MOCK, find: BAR_TOLD, put: "" },
    { name: "mock: the rows are not drawn again when another page comes to the front", file: MOCK, find: DRAWN_AGAIN, put: "            toFront(next);\n" },
    { name: "mock: a state keeps what was noted of the state before", file: MOCK, find: NOTED_ANEW, put: "" },
    { name: "mock: a state keeps what a press of the state before changed of what Home knows", file: MOCK, find: KNOWN_ANEW, put: "" },
    { name: "mock: a press of the strip takes the keyboard from where it was", file: MOCK, find: STRIP_KEYS, put: "" },
    { name: "mock: an error is thrown whenever a state is drawn", file: MOCK, find: STATE, put: `${STATE}    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
];

await faultRun({ faults: FAULTS, walk: "show-rows-mock.mjs", me: "show-rows-faults.mjs", scratchName: "show-rows-faults" });
