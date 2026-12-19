/**
 * WHAT A FRAME OF THE DOCK MAY SHOW. A slot is an app's frame on the stage, drawn under that app's name. The dock
 * cannot read where a frame is; it knows each `load` of the frame, and each message, which the browser hands over
 * with the window and the origin of the document that sent it. The owner's rule (2026-12-13): a frame does not go
 * to another page without the dock, so that the dock can stand for every page it shows. The rule, per frame
 * (agreed with the page library's side, common-lib `dock.ts`, whose messages these are):
 *
 *   - THE DOCK STARTS A LOAD BY MAKING A FRAME: when an app is first shown, when the person reloads it, and when
 *     the page in it asks to go on (`go`, below: the frame that asked is taken away and a new one made). As it
 *     makes the frame it makes A FRESH RANDOM WORD for that load and notes THE PATH it started.
 *   - THE WORD IS FOR THAT LOAD ONLY. At the frame's FIRST `load` the dock posts `{ type: "word", word }` to the
 *     frame's window for the app's origin only (the browser hands it to no document of another origin). A page
 *     may also ask for it (`ask-word`: a library asks once as it starts, so its hello is as early as it ever was;
 *     one that starts after the load never heard the post): answered, to the slot's own window at the app's
 *     origin, only while the frame has loaded no more than once, the word is alive and NO HELLO HAS COME WITH IT
 *     (once the page has greeted, a document that asks is not one that needs it).
 *   - THE COVER OF A FRAME THE DOCK MADE LIFTS ONLY FOR `{ type: "hello", word, path }` from the frame's own window,
 *     at the app's origin, with the living word AND THE PATH THE DOCK STARTED: path, query and fragment, each side
 *     read as the browser reads an address at the app's origin (`new URL(path, origin)`), so a path the browser
 *     wrote its own way (a space as `%20`) is the same path, and one that names another origin is none. The right
 *     word with another path, or with none, is refused: the word is dead and the slot covered. A hello with no
 *     word or another word is nothing (a page built against a library from before the word stays covered).
 *   - AT ANY LATER `load` THE SLOT IS COVERED AT ONCE; what follows depends on whether it was shown. A later load
 *     is not always another document: an engine gives a frame's owner a `load` for some moves INSIDE one document
 *     as well, and nothing the browser tells the dock sets the two apart (gofractally/psibase#2723; measured
 *     2026-12-19: WebKit for a fragment link, `location.hash`, and Back or Forward between places the page made;
 *     WebKit and Chromium for Back to the place the frame started at).
 *       · THE SLOT WAS NOT SHOWN (no hello taken; "Account & keys": not both words back): nothing is posted, THE
 *         WORD IS DEAD and the cover is `left`. Nothing lifts it but the dock starting a load itself: the
 *         person's press on the cover, which makes a new frame.
 *       · THE SLOT WAS SHOWN: the cover is the stage's own ground and nothing is said (`wait`), and THE WORD
 *         LIVES ON WHILE ONE QUESTION IS OPEN. The dock posts `{ type: "still", ask }`, `ask` fresh and random, to
 *         the frame's window for the app's origin only. THE COVER LIFTS ONLY FOR `{ type: "still", ask, word,
 *         path }` from the frame's own window, at the app's origin, with THAT `ask`, the living word, and THE
 *         PATHNAME AND QUERY THE DOCK STARTED (each side read as for a hello, above; the fragment is not
 *         compared). The page library says there THE PATH ITS DOCUMENT LOADED WITH, as in its hello, not where
 *         it is now. That `ask` and word with another pathname or query, or with none: refused, the
 *         word is dead, `left`. An answer with another `ask`, or another word, is nothing. NO SUCH ANSWER WITHIN
 *         THE WAIT (main.ts `STILL_WAIT_MS`): the word is dead and the cover is `left`. ANOTHER `load` WHILE THE
 *         QUESTION IS OPEN: that `ask` is dead and a new one is posted. A hello does not answer the question.
 *   - "ACCOUNT & KEYS" HAS A SECOND WORD. To the frame it opened as its keys view, and to no other, the dock
 *     posts `keys-open` with a word of its own WHEN THAT FRAME'S HELLO IS TAKEN (not at its load: a document that
 *     has not shown it is the page the dock started is told nothing), and the page answers `keys-ready` with it.
 *     The load's word says a document of that origin at that path is there; the `keys-open` word says the dock
 *     chose to open it as its keys view. That slot is shown when BOTH have come back. AT A LATER LOAD it is asked
 *     `still` as any slot is, and only once it was shown (a load between its hello and its `keys-ready` kills
 *     both words); `keys-open` is NOT posted again: which frame the dock opened as its keys view is not what a
 *     later load puts in doubt.
 *   - While a slot is covered nothing of the frame is drawn and no press or key reaches it. Before the hello: the
 *     stage's own ground and nothing said (`wait`), and the dock's note when the wait, counted from the load, runs
 *     out (`silent`).
 *
 * WHAT THE WORD PROVES, AND WHAT IT DOES NOT. Until the page the dock started has greeted, the document that asks
 * for the word may not be that page: it can have moved its frame to another page of its origin before saying
 * hello (the dock counts a load only when the browser reports it, after the new document's scripts have run), and
 * where a dock sets a new address in an old frame it can still be the OLD page (this dock makes a new frame for
 * every load it starts, so no old page is in the window). It is given the word. THE PATH CHECK stops an honest page, and any page on the stock library, there: its hello
 * says its own path. A page that LIES about its own path is stopped only by the node's check of each load's
 * hash. THE WORD ALONE PROVES THE ORIGIN, NEVER THE PAGE.
 *
 * WHAT THE ANSWER TO `still` PROVES, AND WHAT IT DOES NOT. It proves again THE APP'S ORIGIN (the browser's word for
 * the document that answers, in the frame's own window) and, of a page that speaks truly (any page on the stock
 * library), THE PATH ITS DOCUMENT LOADED WITH: that it is of the load the dock started. IT DOES NOT PROVE THE
 * DOCUMENT. The document that greeted holds the word in its
 * memory, and it can hand the word to another document of its own origin (storage, the address, a window or a
 * worker that outlives it); that document, loaded in the frame, answers as the first would, and the slot is
 * uncovered. So the owner's rule holds to the letter for every page on the stock library (it keeps the word in
 * memory only, and a document that did not greet answers nothing), and for a page that sets out to walk around
 * it only as "NOT TO ANOTHER ORIGIN": after a later load the slot stands for "a document of this app's origin,
 * which says it loaded at this path". What such a second document gains: nothing the first could not draw itself.
 * A document of another origin is not posted the question and cannot answer as the app's; a slot that never
 * greeted is never asked; a window or worker that holds the word but is not the frame's own window is not heard.
 *
 * AND WHAT THE PATH IN THE ANSWER IS NOT: WHERE THE DOCUMENT IS NOW. The dock never knew that: a page moves its own
 * pathname and query with `pushState` and `replaceState`, and no engine reports those to the frame's owner. A page
 * that routes within itself and is then given a load inside its document (a fragment link there, Back to a place
 * it pushed, a query it tidied as it started) is the page the dock loaded, and is shown again. An answer that said
 * the present address could refuse only such a page: one that means to deceive says whatever path it likes.
 *
 * ONE MORE LIMIT. A frame that leaves before its first load completes makes the NEXT document the "first load":
 * the browser reports one load, of the document the frame ended at, and the dock posts the word to it (if it is
 * of the app's origin). The path check refuses it unless it is at the same path. So a page that changes its own
 * address before its hello (`replaceState` as it starts, a redirect inside the app's host by the node) is refused
 * too: the check is not loosened for it.
 *
 * Nothing here is the browser's: main.ts makes the words, posts them and hides the frame. This file is the rule.
 */
export type Cover = "wait" | "left" | "silent";

export type Slot = {
    /** The word of the load the dock started, while it lives. None: nothing can lift the cover. */
    word: string | undefined;
    /** "Account & keys" only: the word of the dock's `keys-open`, until `keys-ready` brings it back. */
    keys: string | undefined;
    /** The path the dock started: what a hello must say. */
    path: string;
    /** How many times the frame has loaded. */
    loads: number;
    /** The hello came, with the word and the path. */
    greeted: boolean;
    /** The `ask` of the one question (`still`) the dock has open to the frame, while it is open. */
    still: string | undefined;
    /** Why nothing of the frame is shown; undefined: the frame is shown. */
    cover: Cover | undefined;
};

/** A frame as the dock makes it: its load is the dock's own, with this word, at this path. Covered, nothing said. */
export const slotMade = (word: string, path: string, keys?: string): Slot => ({ word, keys, path, loads: 0, greeted: false, still: undefined, cover: "wait" });

/** The word is dead and the slot covered. */
const dead = (slot: Slot): Slot => ({ ...slot, word: undefined, keys: undefined, greeted: false, still: undefined, cover: "left" });

/** The slot was shown, or was until a question was put to it: its page greeted ("Account & keys": and `keys-ready` came). */
const wasShown = (slot: Slot): boolean => slot.greeted && slot.keys === undefined;

/**
 * The frame's `load`; `ask` is fresh and random, made by the dock for this load. The first is the dock's own
 * (`posts`, below). A later one of a slot that was shown covers it with nothing said and opens the question with
 * `ask` (`asks`, below), in place of any question open before; of any other slot it kills the word (`left`).
 */
export const slotLoaded = (slot: Slot, ask: string): Slot =>
    slot.loads === 0 ? { ...slot, loads: 1 } : wasShown(slot) ? { ...slot, loads: slot.loads + 1, still: ask, cover: "wait" } : { ...dead(slot), loads: slot.loads + 1 };

/** What the dock posts at a load, to the app's origin: the word, at the first load only. */
export const posts = (slot: Slot): string | undefined => (slot.loads === 1 ? slot.word : undefined);

/** What the dock asks at a load, to the app's origin (`{ type: "still", ask }`): the `ask` of the question that load opened. */
export const asks = (slot: Slot): string | undefined => slot.still;

/** The path less its fragment: pathname and query. (Both sides are as the browser wrote them: the first `#` starts the fragment.) */
const lessFragment = (path: string): string => (path.includes("#") ? path.slice(0, path.indexOf("#")) : path);

/**
 * An answer to the dock's question (`still`), from the slot's own frame window, said by a document of `origin`.
 * Uncovered only with the `ask` of the question that is open, the living word, and the pathname and query the dock
 * started. That `ask` and word with another pathname or query, or with none: refused, dead, covered. Anything else
 * (no question open, another `ask`, another word, another origin) is nothing.
 */
export const slotStill = (slot: Slot, origin: string, own: string, ask: unknown, word: unknown, path: unknown): Slot => {
    if (origin !== own || slot.still === undefined || ask !== slot.still) return slot;
    // (The word lives while a question is open.)
    if (word !== slot.word) return slot;
    const said = pathSaid(own, path);
    if (said === undefined || lessFragment(said) !== lessFragment(slot.path)) return dead(slot);
    return { ...slot, still: undefined, cover: undefined };
};

/** The wait for an answer to the question asked with `ask` ran out. Only a slot whose open question is that one is changed: dead, covered. */
export const slotUnanswered = (slot: Slot, ask: string): Slot => (slot.still === ask ? dead(slot) : slot);

/**
 * A page asks for the word (`ask-word`), from the slot's own frame window, a document of `origin`. The word, or
 * nothing. NOT ONCE THE PAGE HAS GREETED: the document the dock started has the word then, and whoever asks after
 * that is the same page, which needs nothing, or another document in its frame, which is to have nothing.
 */
export const slotAsked = (slot: Slot, origin: string, own: string): string | undefined => (origin === own && slot.loads <= 1 && !slot.greeted ? slot.word : undefined);

/**
 * A hello from the slot's own frame window, said by a document of `origin`; `own` is the app's origin. Greeted only
 * with the living word and the path the dock started. The living word with another path: refused, dead, covered.
 * (So too for a page that was shown and then says the word with another path.) WHILE A QUESTION IS OPEN a hello
 * lifts nothing: only the answer to the question does.
 */
export const slotHello = (slot: Slot, origin: string, own: string, word: unknown, path: unknown): Slot => {
    if (origin !== own || typeof word !== "string" || slot.word === undefined || word !== slot.word) return slot;
    if (pathSaid(own, path) !== slot.path) return dead(slot);
    // ("Account & keys": shown when its `keys-ready` has come too.)
    return { ...slot, greeted: true, cover: slot.keys === undefined && slot.still === undefined ? undefined : slot.cover };
};

/**
 * "Account & keys": the word of the `keys-open` the dock posts BECAUSE this hello was taken (`before` the hello,
 * `after` it). Nothing at any other time, and nothing for a slot that is not the keys view.
 */
export const keysOpens = (before: Slot, after: Slot): string | undefined => (!before.greeted && after.greeted ? after.keys : undefined);

/**
 * "Account & keys" answered the dock's `keys-open`: `keys-ready`, from the slot's own frame window, said by a
 * document of `origin`, with the word of that `keys-open`. Shown when the hello has come too.
 */
export const slotKeysReady = (slot: Slot, origin: string, own: string, word: unknown): Slot => {
    if (origin !== own || typeof word !== "string" || slot.keys === undefined || word !== slot.keys) return slot;
    return { ...slot, keys: undefined, cover: slot.greeted ? undefined : slot.cover };
};

/**
 * THE APPROVAL WINDOW'S FRAME is a slot too (made with a word, at the owning app's `approve.html`): what the window
 * does with its page. `shown`: its hello was taken (the word of its load, the path the dock started), and only
 * then is the page drawn, given presses and told who is signed in. `gone`: it left or was refused; nothing of it
 * is shown again. `wait`: nothing yet; a hello with no word or another word leaves it here, and so does a question
 * (`still`) that is open after a later load of its frame.
 */
export const askPage = (slot: Slot): "shown" | "wait" | "gone" => (slot.cover === "left" ? "gone" : slot.greeted && slot.still === undefined ? "shown" : "wait");

/** The wait after the frame's first load ran out. Only a frame still waiting is changed by it. */
export const slotWaited = (slot: Slot): Slot => (slot.cover === "wait" && slot.loads === 1 ? { ...slot, cover: "silent" } : slot);

/**
 * A PAGE ASKS TO GO ON TO ANOTHER PAGE OF ITS APP (`{ type: "go", path }`), heard from the slot's own frame window
 * and the app's own origin (main.ts holds both before this is asked). The dock then loads `path` at the app's
 * origin ITSELF (`path` is what the page gave: pathname, search and fragment), in a new frame in the slot (so it
 * is a real load whatever the address, a fragment too, and no entry of the tab's history is the frame's: Back never
 * moves a frame behind the dock). The document that asked is gone with its frame, so one go is all it can have
 * taken. Refused, with the reason the page is told:
 */
export type GoAsked = {
    /** What the message gave as the path. */
    path: unknown;
    /** An app the message names, if it names one: a page goes on in its own slot only. */
    named: unknown;
    /** The slot's app. */
    app: string;
    /** The slot is "Account & keys": it asks for the tab with `want: "go"` and nothing else. */
    keys: boolean;
    /** The slot now. */
    slot: Slot;
    /** An approval window is over this app: nothing under it moves. */
    asking: boolean;
    /** desk.ts `isRoute`. */
    isRoute: (path: unknown) => path is string;
};
/** The dock's names for why, as the page library has them (common-lib dock.ts `DockRefusedWhy`, which makes the sentence). */
export type GoRefused = "bad-path" | "not-your-slot" | "keys-slot" | "approval-open" | "busy";
export const goRuling = (asked: GoAsked): { go: string } | { why: GoRefused } => {
    // "Account & keys" stays on its own page: it asks for the tab with `want: "go"`.
    if (asked.keys) return { why: "keys-slot" };
    // A page goes on in its own app's slot only.
    if (asked.named !== undefined && asked.named !== asked.app) return { why: "not-your-slot" };
    if (!asked.isRoute(asked.path)) return { why: "bad-path" };
    // The page that asks is not the one shown for this app: it is dead (it left or was refused, at any time: not
    // this slot's page any more), its frame's own load is still on its way or the dock's question to it is open
    // (`busy`: in a moment it is shown, or dead), or it never brought its word back.
    if (asked.slot.cover) return { why: asked.slot.cover !== "left" && (asked.slot.loads === 0 || asked.slot.still !== undefined) ? "busy" : "not-your-slot" };
    if (asked.asking) return { why: "approval-open" };
    return { go: asked.path };
};

/** A word of `bytes` random bytes, as text. (main.ts gives the browser's `crypto.getRandomValues`.) */
export const wordOf = (bytes: Uint8Array): string => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
/** How many random bytes a word is: 192 bits. */
export const WORD_BYTES = 24;

/** The path of an address the dock starts, as the document at it reads its own: pathname, search and fragment. */
export const pathAsRead = (origin: string, path: string): string => {
    const at = new URL(`${origin}${path}`);
    return `${at.pathname}${at.search}${at.hash}`;
};

/**
 * THE PATH THE NODE SERVES. The dock starts each load at the path the node will serve it at, because the hello must
 * say the path the dock started and the page library says the address its document has. The one case where the
 * two differ by the node's doing: an app's site answers a FOLDER asked without its last slash with a redirect to
 * the path with it (`/account` to `/account/`; Ipfs query-service `site.rs`). The dock cannot tell a folder from a
 * file or a route the app's page reads itself by the path's letters, so it ASKS THE NODE, through its own host
 * (`/proxy/<app><path>`, which answers a redirect with a refusal that says so and never follows it), for the path
 * as it is and with the slash, and starts the path with the slash only when the first is redirected and the
 * second is served. Anything else is started as it is; a redirect that goes elsewhere (the node's gate, to the
 * sign-in page) is then a document the dock did not start, and the slot stays covered.
 */
export type Served = "redirect" | "served" | "none";

const partsOf = (path: string): [string, string] => {
    const at = path.search(/[?#]/);
    return at < 0 ? [path, ""] : [path.slice(0, at), path.slice(at)];
};

/** Whether the node is asked at all: not for a path that ends in a slash, nor one whose last part names a file (`x.html`). */
export const mayBeFolder = (path: string): boolean => {
    const [pathname] = partsOf(path);
    return !pathname.endsWith("/") && !pathname.slice(pathname.lastIndexOf("/") + 1).includes(".");
};

/** The path with a slash at the end of its pathname; the query and fragment as they were. */
export const withSlash = (path: string): string => {
    const [pathname, rest] = partsOf(path);
    return `${pathname}/${rest}`;
};

/** The path the dock starts, from how the node answered for the path as it is and with the slash. */
export const canonicalOf = (path: string, asIs: Served, slashed: Served): string => (mayBeFolder(path) && asIs === "redirect" && slashed === "served" ? withSlash(path) : path);

/** How the node answered through `/proxy/`: its status, and the words of its refusal if it gave any. */
export const servedAs = (status: number, error: unknown): Served =>
    status === 502 && typeof error === "string" && error.includes("redirect") ? "redirect" : status === 200 || status === 403 ? "served" : "none";

/**
 * The path a hello says, read the same way: as an address at the app's origin, its pathname, search and fragment.
 * Nothing for what is not text, does not read as an address, or reads as one of ANOTHER origin (`//other/`, a
 * whole address): that is no path of this app.
 */
export const pathSaid = (origin: string, path: unknown): string | undefined => {
    if (typeof path !== "string") return undefined;
    try {
        const at = new URL(path, origin);
        return at.origin === origin ? `${at.pathname}${at.search}${at.hash}` : undefined;
    } catch {
        return undefined;
    }
};

/** What the dock says over a slot whose page went elsewhere, and the one press. */
export const leftWords = (name: string): { said: string; press: string } => ({ said: `${name}'s page left for another page.`, press: `Reload ${name}` });
