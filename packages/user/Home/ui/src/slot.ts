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
 *   - AT ANY LATER `load` THE WORD IS NOT POSTED AGAIN, AND THE SLOT IS IN DOUBT ("A later load", below): the
 *     document that holds the word has to show it is still the one in the frame, and until it has, nothing of the
 *     frame is taken. No answer: THE WORD IS DEAD and the slot is covered (`left`). Nothing lifts a dead slot but
 *     the dock starting a load itself: the person's press on the cover, which makes a new frame.
 *   - THE COVER LIFTS ONLY FOR `{ type: "hello", word, path }` from the frame's own window, at the app's origin,
 *     with the living word AND THE PATH THE DOCK STARTED: path, query and fragment, each side read as the browser
 *     reads an address at the app's origin (`new URL(path, origin)`), so a path the browser wrote its own way
 *     (a space as `%20`) is the same path, and one that names another origin is none. The right word with
 *     another path, or with none, is refused: the word is dead and the slot covered. A hello with no word or
 *     another word is nothing (a page built against a library from before the word stays covered).
 *   - "ACCOUNT & KEYS" HAS A SECOND WORD. To the frame it opened as its keys view, and to no other, the dock
 *     posts `keys-open` with a word of its own WHEN THAT FRAME'S HELLO IS TAKEN (not at its load: a document that
 *     has not shown it is the page the dock started is told nothing), and the page answers `keys-ready` with it.
 *     The load's word says a document of that origin at that path is there; the `keys-open` word says the dock
 *     chose to open it as its keys view. That slot is shown when BOTH have come back.
 *   - Until then nothing of the frame is drawn and no press or key reaches it: the stage's own ground and nothing
 *     said (`wait`), and the dock's note when the wait, counted from the load, runs out (`silent`).
 *
 * WHAT THE WORD PROVES, AND WHAT IT DOES NOT. Until the page the dock started has greeted, the document that asks
 * for the word may not be that page: it can have moved its frame to another page of its origin before saying
 * hello (the dock counts a load only when the browser reports it, after the new document's scripts have run), and
 * where a dock sets a new address in an old frame it can still be the OLD page (this dock makes a new frame for
 * every load it starts, so no old page is in the window). It is given the word. THE PATH CHECK stops an honest page, and any page on the stock library, there: its hello
 * says its own path. A page that LIES about its own path is stopped only by the node's check of each load's
 * hash. THE WORD ALONE PROVES THE ORIGIN, NEVER THE PAGE.
 *
 * ONE MORE LIMIT. A frame that leaves before its first load completes makes the NEXT document the "first load":
 * the browser reports one load, of the document the frame ended at, and the dock posts the word to it (if it is
 * of the app's origin). The path check refuses it unless it is at the same path. So a page that changes its own
 * address before its hello (`replaceState` as it starts, a redirect inside the app's host by the node) is refused
 * too: the check is not loosened for it.
 *
 * A LATER LOAD: THE SLOT IN DOUBT (gofractally/psibase#3020). A `load` of the frame after its first used to kill the
 * word at once, on the reading that only a new document loads. That reading is wrong: a browser fires the `load` of
 * the frame's element again WITH THE SAME DOCUMENT IN IT (recorded when the tab steps back over a place the page had
 * pushed into the browser's history: the same document, nothing fetched, and the dock covered it). Why a browser
 * does so is not known, and nothing here rests on a reason. The dock cannot read a frame of another origin, so at a
 * later load it knows only that the document MAY be another. It asks:
 *
 *   1. FROM THAT LOAD THE SLOT IS IN DOUBT (`inDoubt`). Nothing the frame says is taken and no press or key reaches
 *      it, as before its hello; the one thing heard is the answer below. THE FRAME STAYS DRAWN meanwhile, so that
 *      the same page does not blink at every step back. (main.ts keeps what the frame's window says at the app's
 *      origin in doubt, in its order: taken when the answer has come, since the document that answers was there all
 *      the while; let go when it has not. NO MORE THAN `HELD_IN_DOUBT` THINGS ARE KEPT IN ONE DOUBT: one more ends
 *      it, dead, `slotHeld`.)
 *   2. THE DOCK POSTS A FRESH RANDOM CHALLENGE, as long as a word, to the frame's window FOR THE APP'S ORIGIN ONLY:
 *      `{ type: "challenge", challenge }` (`asksProof`). It is no secret: it only says which load is asked about.
 *   3. THE DOCUMENT THAT HOLDS THE WORD ANSWERS `{ type: "proof", word, challenge }` (common-lib `dock.ts`), heard
 *      from the slot's own frame window at the app's origin (`slotProved`). The slot is then as it was before the
 *      doubt, with the load counted. A document that came into the frame later cannot answer: it was never given
 *      the word. THE WORD IS POSTED AT THE FIRST LOAD ONLY (`posts`) AND GIVEN TO NOBODY WHO ASKS ONCE THE PAGE HAS
 *      GREETED OR THE FRAME HAS LOADED TWICE (`slotAsked`): in doubt and after it, both give nothing. The library
 *      keeps the word in its document's own memory and writes it nowhere a later document could read it.
 *   4. NO ANSWER WITHIN `PROOF_WAIT_MS`: dead, covered `left` (`slotUnproved`). One wait for one answer: nothing is
 *      asked twice, and nothing is asked on a clock.
 *   5. ANY OTHER ANSWER LIFTS NOTHING: another challenge, another origin, an answer when no doubt is open (a second
 *      one). THE RIGHT CHALLENGE WITH ANOTHER WORD, OR NONE, KILLS AT ONCE: only a document of the app's origin in
 *      this frame was handed the challenge, and this one does not hold the word.
 *   6. ONLY A SLOT THAT IS SHOWN CAN BE IN DOUBT. A later load before the hello (the document was replaced before
 *      it answered), a later load of a slot already in doubt, and one of a slot that is covered: dead at once, as
 *      before. THE APPROVAL WINDOW'S FRAME IS UNDER THE SAME RULE (`askPage`: `wait` in doubt, and no press).
 *
 * WHAT THE DOUBT DOES NOT CLOSE, AND WHAT IT COSTS. A document the frame went to is on the screen from the moment the
 * browser shows it, and the dock hears of it only at its `load`: that was so before this rule and is so now. The
 * doubt adds, for a document that cannot answer, the length of the wait in which it is still drawn under the app's
 * name; it gets no press and no key in that time, where before the load it gets both. A page built against a library
 * from before the challenge, and one that keeps its own few words with the dock ("Account & keys"), cannot answer:
 * covered at a later load as before, when the wait has run out. The answer proves what the word proves and no more:
 * THE ORIGIN, NEVER THE PAGE (a document of the app's origin that can reach the one holding the word can read it
 * there, as it can do anything else to that document).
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
    /** Why nothing of the frame is shown; undefined: the frame is shown. */
    cover: Cover | undefined;
    /** IN DOUBT: the challenge the dock posted at a load after the first, until it comes back with the word or the wait ends. Undefined: no doubt. */
    doubt: string | undefined;
};

/** A frame as the dock makes it: its load is the dock's own, with this word, at this path. Covered, nothing said. */
export const slotMade = (word: string, path: string, keys?: string): Slot => ({ word, keys, path, loads: 0, greeted: false, cover: "wait", doubt: undefined });

/** The word is dead and the slot covered. */
const dead = (slot: Slot): Slot => ({ ...slot, word: undefined, keys: undefined, greeted: false, cover: "left", doubt: undefined });

/**
 * HOW LONG THE ONE ANSWER TO A CHALLENGE IS WAITED FOR ("A later load", 4). Some eight to ten times the slowest
 * answers seen, and never above half a second. MEASURED (2026-12-21) in the dock's own built page with the library as
 * built, from the frame's later load to the answer in the dock's window, on a desktop machine that was busy with other
 * work (e2e/slot-doubt.mjs, part 1, which prints what it measures each time it is run; about ten runs an engine,
 * eight answers or more a run): Chromium 159, about 1 ms each but for the first of a page's life, which took some 25
 * to 40 ms (why the first is slow is not known); Playwright's WebKit 27.2, none above 2 ms. A slower machine has not
 * been measured.
 */
export const PROOF_WAIT_MS = 330;

/** IN DOUBT: nothing the frame says is taken, and no press or key reaches it, until the word has come back with the challenge. */
export const inDoubt = (slot: Slot): boolean => slot.doubt !== undefined;

/**
 * The frame's `load`. The first is the dock's own (`posts`, below). ANY LATER ONE PUTS A SLOT THAT IS SHOWN IN DOUBT,
 * with `challenge` (fresh and random: main.ts makes it) as what its document is asked; a slot that is not shown (no
 * hello yet, covered, or in doubt already) is dead at once.
 */
export const slotLoaded = (slot: Slot, challenge: string): Slot => {
    if (slot.loads === 0) return { ...slot, loads: 1 };
    const loads = slot.loads + 1;
    return slot.word !== undefined && slot.greeted && slot.cover === undefined && slot.doubt === undefined ? { ...slot, loads, doubt: challenge } : { ...dead(slot), loads };
};

/** What the dock posts at a load, to the app's origin: the word, at the first load only. */
export const posts = (slot: Slot): string | undefined => (slot.loads === 1 ? slot.word : undefined);

/**
 * The challenge the dock posts BECAUSE this load put the slot in doubt (`before` the load, `after` it), to the frame's
 * window for the app's origin. Nothing at any other time: asked once for a doubt, never again.
 */
export const asksProof = (before: Slot, after: Slot): string | undefined => (before.doubt === undefined ? after.doubt : undefined);

/**
 * AN ANSWER TO THE CHALLENGE (`proof`), from the slot's own frame window, said by a document of `origin`. With the
 * challenge of the open doubt AND the living word: the slot is as before the doubt (the load stays counted). With
 * that challenge and another word, or none: dead. Anything else (another challenge, another origin, no doubt open)
 * changes nothing.
 */
export const slotProved = (slot: Slot, origin: string, own: string, word: unknown, challenge: unknown): Slot => {
    if (origin !== own || slot.doubt === undefined || challenge !== slot.doubt) return slot;
    // (Only text that is the living word. A slot with no word has none to bring back, whatever is said.)
    if (typeof word !== "string" || word !== slot.word) return dead(slot);
    return { ...slot, doubt: undefined };
};

/** The wait for the answer to `challenge` ran out. Only the doubt that challenge opened is ended by it: dead. */
export const slotUnproved = (slot: Slot, challenge: string): Slot => (slot.doubt === challenge ? dead(slot) : slot);

/**
 * HOW MANY THINGS A FRAME'S WINDOW MAY SAY IN ONE DOUBT AND HAVE THEM KEPT for the answer ("A later load", 1; main.ts
 * `saidInDoubt`). A page that answers does so in about a millisecond and says little meanwhile. The bound is there so
 * that a document in the frame cannot make the dock keep without end for the length of the wait.
 */
export const HELD_IN_DOUBT = 64;

/**
 * The frame's window said one more thing in doubt, at the app's origin, with `held` things kept already. While there
 * is room the slot is as it is, and main.ts keeps the thing. ONE MORE THAN `HELD_IN_DOUBT` ENDS THE DOUBT: dead,
 * covered `left`, and nothing that was kept is taken. A slot that is not in doubt is not moved by this.
 */
export const slotHeld = (slot: Slot, held: number): Slot => (slot.doubt !== undefined && held >= HELD_IN_DOUBT ? dead(slot) : slot);

/**
 * A page asks for the word (`ask-word`), from the slot's own frame window, a document of `origin`. The word, or
 * nothing. NOT ONCE THE PAGE HAS GREETED: the document the dock started has the word then, and whoever asks after
 * that is the same page, which needs nothing, or another document in its frame, which is to have nothing.
 */
export const slotAsked = (slot: Slot, origin: string, own: string): string | undefined => (origin === own && slot.loads <= 1 && !slot.greeted ? slot.word : undefined);

/**
 * A hello from the slot's own frame window, said by a document of `origin`; `own` is the app's origin. Greeted only
 * with the living word and the path the dock started. The living word with another path: refused, dead, covered.
 * (So too for a page that was shown and then says the word with another path.)
 */
export const slotHello = (slot: Slot, origin: string, own: string, word: unknown, path: unknown): Slot => {
    // (IN DOUBT nothing the frame says is taken but the answer to the challenge: a hello changes nothing.)
    if (slot.doubt !== undefined) return slot;
    if (origin !== own || typeof word !== "string" || slot.word === undefined || word !== slot.word) return slot;
    if (pathSaid(own, path) !== slot.path) return dead(slot);
    // ("Account & keys": shown when its `keys-ready` has come too.)
    return { ...slot, greeted: true, cover: slot.keys === undefined ? undefined : slot.cover };
};

/**
 * "Account & keys": the word of the `keys-open` the dock posts BECAUSE this hello was taken (`before` the hello,
 * `after` it). Nothing at any other time, and nothing for a slot that is not the keys view.
 */
export const keysOpens = (before: Slot, after: Slot): string | undefined => (!before.greeted && after.greeted ? after.keys : undefined);

/**
 * "Account & keys" answered the dock's `keys-open`: `keys-ready`, from the slot's own frame window, said by a
 * document of `origin`, with the word of that `keys-open`. Shown when the hello has come too. (A slot in doubt was
 * shown, so its `keys-open` word has come back already and is no more: nothing here moves it.)
 */
export const slotKeysReady = (slot: Slot, origin: string, own: string, word: unknown): Slot => {
    if (origin !== own || typeof word !== "string" || slot.keys === undefined || word !== slot.keys) return slot;
    return { ...slot, keys: undefined, cover: slot.greeted ? undefined : slot.cover };
};

/**
 * THE APPROVAL WINDOW'S FRAME is a slot too (made with a word, at the owning app's `approve.html`): what the window
 * does with its page. `shown`: its hello was taken (the word of its load, the path the dock started), and only
 * then is the page drawn, given presses and told who is signed in. `gone`: it left or was refused; nothing of it
 * is shown again. `wait`: nothing yet; a hello with no word or another word leaves it here. IN DOUBT (a later load
 * of a page that was shown): `wait` again, and no press, until the word has come back with the challenge.
 */
export const askPage = (slot: Slot): "shown" | "wait" | "gone" => (slot.cover === "left" ? "gone" : slot.greeted && slot.doubt === undefined ? "shown" : "wait");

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
    // this slot's page any more), its frame's own load is still on its way (`busy`), it never brought its word back,
    // or its slot is in doubt (not known to be this slot's page until it has answered).
    if (asked.slot.cover || asked.slot.doubt !== undefined) return { why: asked.slot.cover !== "left" && asked.slot.loads === 0 ? "busy" : "not-your-slot" };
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
