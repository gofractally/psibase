// A WINDOW WITH A SECRET ON ITS PAGE: NO PICTURE OF IT IS TAKEN AND ITS TEXT IS NOT READ.
//
// A walk can have a signing key on a page: shown by the vault's page where the person exports it, typed into the
// sign-in page's form where they bring it to another browser. A walk's pictures and the text a failed step prints of
// its window (signin-lib.mjs `snap`, `step`) are files on disk and lines of a kept log. So that neither can hold the
// key, whatever fails and wherever:
//
//   - the walk MARKS the window before the key can be on its page (`on`), and takes the mark off (`off`) only once it
//     has READ that the page holds the key no more;
//   - of a marked window `picture` does not call what takes the picture, and `text` does not call what reads the text:
//     each gives fixed words that say why, and those stand where the file's name or the text would;
//   - a step that fails in between never reaches `off`, so what the failure records of that window is its address,
//     its frames' addresses and the end of its log, and nothing of what the page shows;
//   - AND THE END OF ITS LOG ONLY ONCE THE WALK HAS SAID A KEY (`log`). Between the mark and the key's reading the
//     page may have written to its console a key the walk has not read yet, and the one place below knows only the
//     keys that were said: until one was, `log` does not call what reads the log, and fixed words stand in its place.
//     ONE PLACE DECIDES IT, here beside the marks, told by the walk's own keys (`secretLines().said`).
//
// AND WHAT THE WALK'S PROCESS WRITES HOLDS NO KEY THE WALK HAS READ (`secretLines`).
//
// The marks keep a key out of a picture and out of the page's text. A key can reach a line another way: a page writes
// it to its console and a failed step prints the end of the window's log; an error of the browser library repeats what
// was to be typed; a line of the library's own debugging. So the walk SAYS which key it has read (`say`), and from
// then on everything the process writes passes ONE PLACE (`through`, put on both of the process's streams by `guard`),
// which writes fixed words where the key stood:
//
//   - the key as it was read, AND ANY PIECE OF IT of PIECE characters or more (`holdsKey`; of a window's log, line by
//     line, `someHoldsKey`): a window's log keeps the first 300 characters of a console line, and a key that began
//     before the cut is a piece there;
//   - text and bytes alike;
//   - AN ERROR NOBODY CAUGHT, which the runtime prints by itself, past both streams: once a key was said, the
//     process's uncaught errors are written through the same place, and the process ends as it would have (status 1);
//   - WITH NO KEY SAID NOTHING IS CHANGED: every write is handed on exactly as it came, and nothing is asked of the
//     process. A walk that reads no key runs as it did.
//
// THE LIMITS. ONCE ANY KEY WAS SAID the end of a marked window's log is printed, and the keys said so far are kept
// out of it: a second key on that page, which the walk has not read yet, is not known here. (Who says keys: every walk
// that makes a person says that person's key file's text, and says it before it is typed, so no key of that kind is on
// a page unsaid (signin-lib.mjs `signUp`, person-by-key.mjs); import-key.mjs says the keys it types before it types
// any; sign-in-flow.mjs reads one key off a page, and says it as it is read.)
// A key that two writes put out in two pieces is found only where a piece has PIECE characters or more.
// The key in another form than the text that was read (its bytes, a key file made of it) is not known here. What the
// browser, or any other process, writes for itself does not pass the walk's streams.
//
// No browser is needed to hold this: ./secret-on-page.selftest.mjs hands it stand-ins that record whether they were
// called, and what they were given to write.

/** What stands where a picture's file would be named. */
export const NO_PICTURE = "no picture: a key may be on this window's page";
/** What stands where the page's text would be. */
export const NO_TEXT = "not read: a key may be on this window's page";
/** What stands where the end of the window's log would be. */
export const NO_LOG = "the end of this window's log is not printed: a key may be on its page, and the walk has read none yet";

/**
 * The windows of one walk that have a secret on their page, and what is recorded of a window. `keySaid`: whether the
 * walk has said a key it read (`secretLines().said`); a list that is told nothing of it is one of a walk that has
 * said none.
 */
export const secretPages = (keySaid = () => false) => {
    const marked = new Set();
    return {
        /** A secret can be on `window`'s page from here. */
        on: (window) => void marked.add(window),
        /** It is there no more: the caller has read that it is not. */
        off: (window) => void marked.delete(window),
        /** What `take` gives (a picture's file), or NO_PICTURE where a secret is on `window`'s page: `take` is then NOT CALLED. */
        picture: async (window, take) => (marked.has(window) ? NO_PICTURE : await take()),
        /** What `read` gives (the page's text), or NO_TEXT where a secret is on `window`'s page: `read` is then NOT CALLED. */
        text: async (window, read) => (marked.has(window) ? NO_TEXT : await read()),
        /**
         * What `read` gives (the end of the window's log, its lines), or NO_LOG alone where a secret is on `window`'s
         * page AND THE WALK HAS SAID NO KEY: `read` is then NOT CALLED. Once a key was said the lines are read: they
         * are written through the one place, which keeps the keys that were said out of them (`secretLines`).
         */
        log: (window, read) => (marked.has(window) && !keySaid() ? [NO_LOG] : read()),
    };
};

/** What stands in a line where a key the walk has read stood, or a piece of it. */
export const NO_KEY = "(a key the walk has read: not repeated)";
/** A piece of a key of this many characters or more is taken for the key. */
export const PIECE = 16;

/** Whether `text` holds `secret`, or a piece of it of PIECE characters or more. (Every such piece holds one of exactly PIECE.) */
export const holdsKey = (text, secret) => {
    for (let from = 0; from + PIECE <= secret.length; from += 1) if (text.includes(secret.slice(from, from + PIECE))) return true;
    return false;
};
/** Whether one of `texts` holds it (`holdsKey`): for a window's log, line by line, which a walk holds before it takes a window's mark off. */
export const someHoldsKey = (texts, secret) => texts.some((text) => holdsKey(text, secret));

/** `text` with every piece of `secret` of PIECE characters or more replaced by NO_KEY; `text` as it is where it holds none. */
const without = (text, secret) => {
    if (!holdsKey(text, secret)) return text;
    let out = "";
    for (let at = 0; at < text.length; ) {
        // (The longest piece of the secret that begins at this character.)
        let most = 0;
        for (let from = secret.indexOf(text[at]); from !== -1; from = secret.indexOf(text[at], from + 1)) {
            let n = 0;
            while (from + n < secret.length && at + n < text.length && secret[from + n] === text[at + n]) n += 1;
            if (n > most) most = n;
        }
        if (most >= PIECE) {
            out += NO_KEY;
            at += most;
        } else {
            out += text[at];
            at += 1;
        }
    }
    return out;
};

/** The keys one walk has read, and what its process writes. */
export const secretLines = () => {
    const read = [];
    let guarded;
    let taken = false;
    /** `text` with no key that was said in it, nor a piece of one. */
    const clean = (text) => read.reduce((line, secret) => without(line, secret), text);
    /** What is written in `chunk`'s place: `chunk` itself where no key was said, or it holds none. */
    const cleaned = (chunk) => {
        if (!read.length) return chunk;
        if (typeof chunk === "string") return clean(chunk);
        if (!(chunk instanceof Uint8Array)) return chunk;
        const text = Buffer.from(chunk.buffer, chunk.byteOffset, chunk.byteLength).toString("utf8");
        const safe = clean(text);
        return safe === text ? chunk : Buffer.from(safe, "utf8");
    };
    /** `write` (a stream's own), handed what it is given with no key in it; everything else as it came, and its answer given back. */
    const through =
        (write) =>
        (chunk, ...rest) =>
            write(cleaned(chunk), ...rest);
    /** The process's uncaught errors are written through its guarded stream, once a key was said and the process is guarded. */
    const takeUncaught = () => {
        if (taken || !guarded || !read.length) return;
        taken = true;
        const proc = guarded;
        proc.on("uncaughtException", (e) => void proc.stderr.write(`${e?.stack ?? e}\n`, () => proc.exit(1)));
    };
    return {
        /** The walk has read `secret` (a key, as text): from here nothing that passes `through` holds it, or a piece of it. */
        say: (secret) => {
            if (typeof secret !== "string" || secret.length < PIECE) throw new Error(`a key the walk says it has read is a text of ${PIECE} characters or more`);
            if (!read.includes(secret)) read.push(secret);
            takeUncaught();
        },
        /** Whether the walk has said a key: from the first one on, what passes `through` holds none of those said. */
        said: () => read.length > 0,
        clean,
        through,
        /** `proc` (the walk's process): both of its streams write `through`, and its uncaught errors too once a key was said. */
        guard: (proc) => {
            for (const stream of [proc.stdout, proc.stderr]) stream.write = through(stream.write.bind(stream));
            guarded = proc;
            takeUncaught();
        },
    };
};
