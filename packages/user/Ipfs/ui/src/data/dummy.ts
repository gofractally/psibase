// THE DUMMY DATA LAYER: made-up places, files, sizes and speeds, and transfers that move by a clock.
// Scenarios: typical · empty (nothing kept at any place) · no-hosts (the person has chosen no host) · quota-full
// (the first host has no room left) · transfers (an upload, a paused move and a failed copy are under way) ·
// host-down (Nordhost does not answer) · no-keys (the account has no vault keys) · slow · error.
// open-mirror (anyone may run a mirror of the network; otherwise its nodes have 13 operators).
// Where the page is open, for what "This device" says of keeping (typical: a tab of a browser that offers to
// install) · safari-tab (a tab of Safari) · tab-no-prompt (a tab of a browser that offers nothing: Home’s how-to) ·
// tab-has-app (a tab of a browser that has the app already) · persisted (a tab; the browser said it keeps what is
// here) · installed (the installed app).
import { act, answer, is, wait } from "@shared/lib/dummy";
import { askDockToInstall, askHomeToAllow } from "@shared/lib/dummy-dock";

import { type Data, type FileRow, type Location, NoRoom, type Transfer } from "./api";

const GB = 2 ** 30;
const MB = 2 ** 20;
const KB = 1024;
const now = Date.now();
const PSIBER = "host:psiber.psinet.example";
const NORD = "host:nordhost.example";
const KUMO = "host:kumo.example";
const ATTIC = "host:attic.example";

const place = (l: Partial<Location> & Pick<Location, "id" | "kind" | "title">): Location => ({
    domain: "", state: "ok", inNetwork: true, first: false, thisDeviceOnly: false, usedBytes: 0, quotaBytes: 0, price: "", ms: null, seen: now - 30000, ...l,
});

const hosts = (): Location[] =>
    is("no-hosts")
        ? []
        : [
              place({ id: PSIBER, kind: "host", title: "Psiber", domain: "psiber.psinet.example", first: true, usedBytes: is("quota-full") ? 10 * GB - 6 * MB : is("empty") ? 0 : 1.3 * GB, quotaBytes: 10 * GB, price: "0.80 PSI per GB each month", ms: 18, state: is("no-keys") ? "no-keys" : "ok" }),
              place({ id: NORD, kind: "host", title: "Nordhost", domain: "nordhost.example", inNetwork: false, usedBytes: is("empty") ? 0 : 600 * MB, quotaBytes: 5 * GB, price: "0.55 PSI per GB each month", ms: is("host-down") ? null : 64, state: is("no-keys") ? "no-keys" : is("host-down") ? "unreachable" : "ok", seen: is("host-down") ? now - 3 * 3600000 : now - 30000 }),
              place({ id: KUMO, kind: "host", title: "Kumo", domain: "kumo.example", inNetwork: false, quotaBytes: 2 * GB, price: "0.40 PSI per GB each month", state: "needs-approval", seen: 0 }),
              place({ id: ATTIC, kind: "host", title: "attic.example", domain: "attic.example", inNetwork: false, thisDeviceOnly: true, state: "not-verified", seen: now - 60000 }),
          ];

const places: Location[] = [
    place({ id: "device", kind: "device", title: "This device", usedBytes: is("empty") ? 0 : 412 * MB, quotaBytes: 2 * GB, price: "free" }),
    place({ id: "network", kind: "network", title: "Psinet", usedBytes: is("empty") ? 0 : 38 * MB, price: "0.42 PSI to keep 1 MB · every node has it" }),
    ...hosts(),
    place({ id: "ipfs", kind: "ipfs", title: "By content id" }),
];

type Kept = Omit<FileRow, "alsoAt">;
const file = (name: string, size: number, cid: string, more: Partial<Kept> = {}): Kept => ({ name, size, cid, folder: false, sealed: false, read: "listed", readers: 0, time: now - 86400000 * 3, ...more });
const kept: Record<string, Kept[]> = is("empty")
    ? {}
    : {
          device: [file("notes.md", 4200, "bafk…q2a"), file("holiday.mov", 380 * MB, "bafy…m7e"), file("scan-passport.pdf", 2.1 * MB, "bafk…x9c"), file("drafts", 0, "bafy…dr", { folder: true })],
          network: [
              file("site", 0, "bafy…site", { folder: true, read: "public" }),
              file("avatar.png", 96 * KB, "bafk…av1", { read: "public" }),
              file("handbook.pdf", 1.2 * MB, "bafk…hb4", { read: "signed-in" }),
              file("club-minutes.pdf", 310 * KB, "bafk…cm2", { readers: 3 }),
              file("notes.md", 4200, "bafk…q2a"),
              file("journal.md", 61 * KB, "bafk…jn8", { sealed: true }),
          ],
          [PSIBER]: [
              file("holiday.mov", 380 * MB, "bafy…m7e", { sealed: true }),
              file("scan-passport.pdf", 2.1 * MB, "bafk…x9c", { sealed: true }),
              file("taxes-2026", 0, "bafy…tx", { folder: true, sealed: true }),
              file("press-kit.zip", 18 * MB, "bafy…pk", { read: "public" }),
              file("handbook.pdf", 1.2 * MB, "bafk…hb4", { read: "signed-in" }),
              file("club-minutes.pdf", 310 * KB, "bafk…cm2", { readers: 3 }),
              file("talk-slides.pdf", 6.4 * MB, "bafk…ts"),
          ],
          [NORD]: [file("holiday.mov", 380 * MB, "bafy…m7e", { sealed: true }), file("backups", 0, "bafy…bk", { folder: true, sealed: true })],
      };

const rows = (location: string): FileRow[] =>
    (kept[location] ?? []).map((f) => ({ ...f, alsoAt: Object.keys(kept).filter((other) => other !== location && kept[other].some((g) => g.cid === f.cid)) }));
/** The room the person gave ChainMail in their own Files. */
let appQuota = 2 * MB;
/** The person said yes to the browser’s question: from then on this is the installed app. */
let installedNow = false;
const of = (id: string) => places.find((l) => l.id === id);

// TRANSFERS: they go on by a clock, and whoever listens is told.
let transfers: Transfer[] = is("transfers")
    ? [
          { id: "t1", how: "upload", name: "3 files", from: "", to: PSIBER, doneBytes: 17 * MB, totalBytes: 42 * MB, state: "sending", words: "" },
          { id: "t2", how: "move", name: "holiday.mov", from: "device", to: NORD, doneBytes: 152 * MB, totalBytes: 380 * MB, state: "paused", words: "" },
          { id: "t3", how: "copy", name: "press-kit.zip", from: PSIBER, to: "network", doneBytes: 4 * MB, totalBytes: 18 * MB, state: "failed", words: "The connection was lost. What arrived is kept: it goes on from there." },
      ]
    : [];
const listeners = new Set<(transfers: Transfer[]) => void>();
const tell = () => listeners.forEach((heard) => heard([...transfers]));
let clock: ReturnType<typeof setInterval> | undefined;
const run = () => {
    clock ??= setInterval(() => {
        for (const t of transfers) {
            if (t.state === "sending") {
                t.doneBytes = Math.min(t.totalBytes, t.doneBytes + Math.max(MB, t.totalBytes / 20));
                if (t.doneBytes >= t.totalBytes) t.state = "checking";
            } else if (t.state === "checking") t.state = "done";
        }
        tell();
        if (!transfers.some((t) => t.state === "sending" || t.state === "checking")) {
            clearInterval(clock);
            clock = undefined;
        }
    }, 300);
};
const begin = (transfer: Omit<Transfer, "id" | "doneBytes" | "state" | "words">, land: () => void): string => {
    const id = `t${Date.now()}`;
    transfers = [...transfers, { ...transfer, id, doneBytes: 0, state: "sending", words: "" }];
    // (The files are there once it is done: the dummy puts them at the destination at once and the view lists again when told.)
    land();
    tell();
    run();
    return id;
};
const room = (location: string, bytes: number) => {
    const to = of(location);
    if (to?.quotaBytes && to.usedBytes + bytes > to.quotaBytes) throw new NoRoom(location);
};

export const data: Data = {
    locations: () => answer(() => places.map((l) => ({ ...l }))),
    files: (location) => answer(() => rows(location), { words: "The list did not load: the place did not answer." }),
    upload: async (location, files, { sealed }) => {
        await wait(150);
        const total = files.reduce((sum, f) => sum + f.size, 0);
        room(location, total);
        return begin({ how: "upload", name: files.length === 1 ? files[0].name : `${files.length} files`, from: "", to: location, totalBytes: Math.max(total, MB) }, () => {
            kept[location] = [...(kept[location] ?? []).filter((f) => !files.some((g) => g.name === f.name)), ...files.map((f) => file(f.name, f.size, `bafk…${f.name.slice(0, 3)}`, { sealed: location !== "device" && sealed, time: Date.now() }))];
        });
    },
    send: async (how, from, names, to, { sealed }) => {
        await wait(150);
        const moving = (kept[from] ?? []).filter((f) => names.includes(f.name));
        const total = moving.reduce((sum, f) => sum + f.size, 0);
        room(to, total);
        return begin({ how, name: moving.length === 1 ? moving[0].name : `${moving.length} files`, from, to, totalBytes: Math.max(total, MB) }, () => {
            kept[to] = [...(kept[to] ?? []).filter((f) => !names.includes(f.name)), ...moving.map((f) => ({ ...f, sealed: to !== "device" && sealed, read: "listed" as const, readers: 0, time: Date.now() }))];
            if (how === "move") kept[from] = (kept[from] ?? []).filter((f) => !names.includes(f.name));
        });
    },
    remove: async (location, names) => {
        await act("Nothing was deleted: the place did not answer.");
        kept[location] = (kept[location] ?? []).filter((f) => !names.includes(f.name));
    },
    transfers: () => Promise.resolve([...transfers]),
    onTransfers: (heard) => {
        listeners.add(heard);
        if (transfers.some((t) => t.state === "sending")) run();
        return () => listeners.delete(heard);
    },
    pause: async (id) => {
        transfers = transfers.map((t) => (t.id === id && t.state === "sending" ? { ...t, state: "paused" } : t));
        tell();
    },
    resume: async (id) => {
        transfers = transfers.map((t) => (t.id === id && (t.state === "paused" || t.state === "failed") ? { ...t, state: "sending", words: "" } : t));
        tell();
        run();
    },
    cancel: async (id) => {
        transfers = transfers.filter((t) => t.id !== id);
        tell();
    },
    moreSpace: (location) =>
        answer(() => {
            const at = of(location)!;
            return { location, usedBytes: at.usedBytes, quotaBytes: at.quotaBytes, prepaid: "12.40", choices: [25, 50, 100].map((gb) => ({ quotaBytes: gb * GB, monthly: (gb * 0.8).toFixed(2) })) };
        }, { words: "Psiber did not say what more room costs. Try again." }),
    askForSpace: async (location, quotaBytes) => {
        await act("Your room was not changed: the host did not answer.");
        of(location)!.quotaBytes = quotaBytes;
    },
    appSpace: (app) => answer(() => ({ app, name: "ChainMail", quotaBytes: appQuota, usedBytes: 1.5 * MB, needBytes: Math.max(0, 1.5 * MB + 512 * KB - appQuota), what: "this attachment", pricePerMb: "0.42" }), { words: "Files could not read what ChainMail uses. Try again." }),
    giveAppSpace: async (_app, quotaBytes) => {
        await act("ChainMail's room was not changed: the network did not answer.");
        appQuota = quotaBytes;
    },
    checkAgain: async (location) => {
        await wait(900);
        const at = of(location)!;
        at.seen = at.state === "unreachable" ? at.seen : Date.now();
        return { ...at };
    },
    forget: async (location) => {
        await wait(100);
        places.splice(places.findIndex((l) => l.id === location), 1);
    },
    askHomeToAllow: async (location) => {
        const at = of(location)!;
        const yes = await askHomeToAllow(at.domain);
        if (yes) Object.assign(at, { state: "ok", seen: Date.now(), ms: 212 });
        return yes;
    },
    seal: async (location, names) => {
        await act("Nothing was sealed: the place did not answer.");
        for (const f of kept[location] ?? []) if (names.includes(f.name)) f.sealed = true;
    },
    setRead: async (location, names, read, readers) => {
        await act("Nothing was changed: the place did not answer.");
        for (const f of kept[location] ?? []) if (names.includes(f.name)) Object.assign(f, { read, readers: read === "listed" ? (readers?.length ?? f.readers) : 0 });
    },
    networkTrust: () => answer(() => (is("open-mirror") ? { openToMirror: true } : { openToMirror: false, nodes: 13 }), { sure: true }),
    keeping: () => answer(() => ({ where: installedNow || is("installed") ? ("installed" as const) : ("tab" as const), safari: !installedNow && is("safari-tab"), persisted: is("persisted") }), { sure: true }),
    install: async () => {
        const state = is("safari-tab", "tab-no-prompt") ? "howto" : is("tab-has-app", "installed") ? "installed" : "prompt";
        if (await askDockToInstall(state)) installedNow = true;
        return { state };
    },
    find: (cid) =>
        answer(() => {
            const at = Object.keys(kept).filter((l) => kept[l].some((f) => f.cid === cid));
            const found = at.length ? kept[at[0]].find((f) => f.cid === cid)! : null;
            return found ? { cid, name: found.name, size: found.size, at } : null;
        }),
};
