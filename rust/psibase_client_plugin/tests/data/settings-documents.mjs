// Writes tests/data/settings-documents.jsonl: settings documents AS THE PAGE LIBRARY WRITES THEM, for
// tests/settings.rs to hold the Rust form (src/settings.rs) against. Every line is the text `openSettings`
// (packages/user/CommonApi/common/packages/common-lib/src/settings.ts) handed its vault to seal: nothing
// here writes a document itself.
//
//   node rust/psibase_client_plugin/tests/data/settings-documents.mjs > rust/psibase_client_plugin/tests/data/settings-documents.jsonl
//
// (from the top of the tree; Node 22.18 or later, which reads the TypeScript file as it is). The lines, and
// the clock each was written at, are named in tests/settings.rs: change both together.
const { openSettings } = await import("../../../../packages/user/CommonApi/common/packages/common-lib/src/settings.ts");

/** One user's file, a vault that seals nothing (what it is asked to seal is the line), a device, a clock set by hand. */
const world = () => {
    const w = { file: null, time: 0, lines: [], text: null };
    const seal = { seal: async (plain) => (w.lines.push(new TextDecoder().decode(plain)), plain), open: async (sealed) => sealed };
    const store = { read: async () => w.file, write: async (bytes) => void (w.file = bytes) };
    const cache = { read: () => w.text, write: (text) => void (w.text = text) };
    w.settings = openSettings({ account: "alice", app: "home", name: "preferences", defaults: { appearance: "auto" }, cache, seal, store, now: () => w.time, later: () => 0, cancel: () => {} });
    /** One change at one moment of the clock, written. */
    w.set = async (time, patch) => {
        w.time = time;
        w.settings.set(patch);
        await w.settings.flush();
    };
    return w;
};

// 1, 2: a document with the members the dock keeps (their NAMES are the dock's, `HomeSettings` in
// packages/user/Home/ui/src/desk.ts; what is inside each is made up here) and one member no reader knows
// (`x-later`); then Light chosen, later.
const one = world();
await one.set(1766361600000, {
    appearance: "dark",
    favourites: ["tokens", "chat"],
    reach: { chat: true, forum: false },
    media: { chat: true },
    asks: { shop: false },
    hostsRefused: { shop: ["tracker.example"] },
    launcher: { v: 1, pages: [{ items: ["tokens", { folder: "Café ☕ \"work\"", apps: ["chat", "forum"] }] }] },
    "x-later": { ratio: 0.25, big: 9007199254740991, line: "a\tb\\c", none: null, on: true },
});
await one.set(1766361660000, { appearance: "light" });

// 3, 4: a document in which nothing was chosen for the appearance; then Auto chosen ON A CLOCK THAT IS BEHIND.
const two = world();
await two.set(1766361600000, { favourites: ["tokens"] });
await two.set(1700000000000, { appearance: "auto" });

// 5: the first change of a user who has no file: Dark.
const three = world();
await three.set(1766361600000, { appearance: "dark" });

for (const line of [...one.lines, ...two.lines, ...three.lines]) console.log(line);
