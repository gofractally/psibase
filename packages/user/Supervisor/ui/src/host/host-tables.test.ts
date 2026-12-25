// @vitest-environment node
// THE PLUGINS' KEPT TABLES IN THE HOST (host.ts `table_*`, `plugin`; the store: tables.ts).
//
// A plugin keeps a table in one of the host's two buckets, `local` (this device) or `shared` (all devices of this
// user), and names the bucket in every table call. Here: the word reaches the store at every call, as the plugin
// said it; a call the store refuses (no bucket: a plugin built before the buckets) is answered with the host's
// refusal in its words; and where two hosts run the same plugin over the same rows (two tabs, each page with its
// own host), a write one of them kept is told to the OTHER's instance of that plugin by its broker, as the host's
// own word (`table_changed`), and what the plugin then answers its page's live query is handed to the page.
//
// The broker here is a stand-in that keeps what it is told (the real one: live-wasm.test.ts); the store is the real
// one, over rows in memory and a stand-in for this origin's BroadcastChannel.
import { describe, expect, it } from "vitest";

import type { HostCall, Outcome } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import { MARKS_BUCKET, MARKS_TABLE } from "./publications";
import { memorySubscribed } from "./subscribed";
import { type TableChannel, type TableStore, createTableStore, memoryBackend } from "./tables";

const turns = () => new Promise((r) => setTimeout(r, 5));
/** Until `check` holds: the turns in between are the host's own (a plugin's file is compiled off this thread). */
const until = async (check: () => boolean, what: string) => {
    const deadline = Date.now() + 5000;
    while (!check()) {
        if (Date.now() > deadline) throw new Error(`never: ${what}`);
        await new Promise((r) => setTimeout(r, 1));
    }
};

/** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, _initialize. */
const smallest = (): Uint8Array => {
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [exported("memory", 2, 0), exported("alloc", 0, 1), exported("deliver", 0, 2), exported("schema", 0, 3), exported("_initialize", 0, 4)];
    return Uint8Array.from([
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        ...section(1, [4, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 0]),
        ...section(3, [5, 0, 1, 2, 1, 3]),
        ...section(5, [1, 0, 1]),
        ...section(7, [exports.length, ...exports.flat()]),
        ...section(10, [5, ...[4, 0, 0x41, 1, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

/** What stands for this origin's BroadcastChannel: every listener of a name hears what is posted under it. */
const hub = () => {
    const listeners = new Map<string, ((message: unknown) => void)[]>();
    return (name: string): TableChannel => ({
        post: (message) => {
            for (const heard of listeners.get(name) ?? []) heard(structuredClone(message));
        },
        listen: (heard) => void (listeners.get(name) ?? listeners.set(name, []).get(name)!).push(heard),
    });
};

type Reply = { id: number; method: string; value: unknown };
const nothing = { log: [], outside: [], hostCalls: [], nextDeadline: 0 };

/**
 * A host of `user` whose store is over `kept` and tells and hears on `air`. Its plugins are the smallest module;
 * what they do is played: a test makes a plugin's host calls (`call`) and reads what each was answered (`replies`).
 * The stand-in broker keeps what it is told changed (`changed`) and answers it with `outcome`, when a test gave one,
 * and keeps every plugin start there was (`started`).
 *
 * `node`: THE NETWORK SERVES EACH APP'S PLUGIN FILE WITH A CONTENT ID (`serves`: for each app its file's version;
 * "broken": bytes that are no module; an app that is not there has none), so that this host asks for the file again
 * when a page of the app connects and starts another file in the place of the one that runs (host.ts `fresh`, `run`,
 * `gone`). Without `node`: a module with no content id, which is never asked for again.
 */
type Served = Map<string, number | "broken">;
const made = (kept: ReturnType<typeof memoryBackend>, air: (name: string) => TableChannel, user = "alice", node?: { serves: Served }) => {
    const real = createTableStore(user, kept, undefined, { chain: "c0ffee", channel: air });
    const tagOf = (version: number | "broken") => `"file-${version}"`;
    const fileOf = (version: number | "broken") => new Response((version === "broken" ? Uint8Array.of(1, 2, 3) : smallest()) as BodyInit, { headers: { ETag: tagOf(version) } });
    const started: string[] = [];
    /** Every call the host made of the store, as it made it. */
    const asked: unknown[][] = [];
    let stopped = 0;
    const tables: TableStore = {
        get: (...args) => (asked.push(["get", ...args]), real.get(...args)),
        range: (...args) => (asked.push(["range", ...args]), real.range(...args)),
        apply: (...args) => (asked.push(["apply", ...args]), real.apply(...args)),
        watch: (app, changed) => {
            const stop = real.watch(app, changed);
            return () => (stopped++, stop());
        },
        forget: (app) => real.forget(app),
    };
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        session: 1,
        token: () => "the-token",
        subscribed: memorySubscribed(),
        loadPlugin: async (app: string) => {
            if (!node) return new WebAssembly.Module(smallest() as BufferSource);
            const version = node.serves.get(app);
            return version === undefined ? undefined : fileOf(version);
        },
        // (As deps.ts `pluginAgain`: "the same" for the content id the host has, the file where it is another, "none" where there is none.)
        pluginAgain: async (app: string, tag: string | undefined) => {
            const version = node!.serves.get(app);
            if (version === undefined) return { file: "none", block: 0 };
            return tag === tagOf(version) ? { file: "same", block: 0 } : { file: fileOf(version), block: 0 };
        },
        tables,
        now: () => 1_000,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const changed: [string, string, string[]][] = [];
    const replies: Reply[] = [];
    const opened: number[] = [];
    let requests = 0;
    const answer: { outcome?: () => Outcome } = {};
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.start = async () =>
        void (inner.broker = {
            listen: () => undefined,
            addPlugin: (app: string) => (started.push(app), nothing),
            setFuelApp: () => undefined,
            live: () => {
                opened.push(++requests);
                return { ...nothing, error: null, request: requests };
            },
            cancel: () => nothing,
            tableChanged: (app: string, table: string, keys: string[]) => {
                changed.push([app, table, keys]);
                return answer.outcome?.() ?? nothing;
            },
        });
    inner.answer = (id, method, json) => void replies.push({ id, method, value: JSON.parse(json) });
    let last = 100;
    /** The plugin of `app` makes a host call; what it was answered, once the store has answered. */
    const call = async (app: string, method: string, args: unknown) => {
        const id = ++last;
        inner.hostCall({ id, from: app, app, origin: app, root: 0, notification: false, confirm: false, method, json: JSON.stringify(args) } as unknown as HostCall);
        await turns();
        const reply = replies.find((r) => r.id === id);
        return reply && [reply.method, reply.value];
    };
    /** A page of `app`, attached, that keeps what it is sent. */
    const page = async (app: string) => {
        const got: Payload[] = [];
        const channel: Channel = { app, page: true, send: (payload) => void got.push(payload) };
        host.attach(channel);
        await turns();
        return { channel, got };
    };
    return { host, call, page, asked, changed, opened, answer, started, stops: () => stopped, tables: real };
};

const write = (table: string, key: string, value: string | null) => ({ table, key, value, check: false, expect: null });
const first = { first: 10, after: null, last: null, before: null };

describe("a plugin's kept tables in the host", () => {
    it("the bucket a call names reaches the store at every call, as the plugin said it, with the app the broker stamped", async () => {
        const h = made(memoryBackend(), hub());
        await h.host.plugin("contacts");
        const buckets = [
            { table: "Contact", bucket: "shared" },
            { table: "Asked", bucket: "local" },
        ];
        const writes = [write("Contact", "B0B0", "11"), write("Asked", "07", "22")];
        expect(await h.call("contacts", "table_apply", { writes, buckets })).toEqual(["ok", true]);
        expect(await h.call("contacts", "table_get", { table: "Contact", key: "B0B0", bucket: "shared" })).toEqual(["ok", "11"]);
        expect(await h.call("contacts", "table_get", { table: "Asked", key: "07", bucket: "local" })).toEqual(["ok", "22"]);
        const page = (await h.call("contacts", "table_range", { table: "Contact", page: first, bucket: "shared" })) as [string, { edges: { node: string }[] }];
        expect([page[0], page[1].edges.map((edge) => edge.node)]).toEqual(["ok", ["11"]]);
        expect(h.asked).toEqual([
            ["apply", "contacts", writes, buckets],
            ["get", "contacts", "Contact", "B0B0", "shared"],
            ["get", "contacts", "Asked", "07", "local"],
            ["range", "contacts", "Contact", first, "shared"],
        ]);
    });

    it("a call that names no bucket, or another bucket than before, is answered with the host's refusal in its words", async () => {
        const h = made(memoryBackend(), hub());
        await h.host.plugin("contacts");
        const built = "this plugin was built before tables said local or shared: build it again";
        // (As the broker hands on the call of a plugin built before the buckets: the member is null.)
        expect(await h.call("contacts", "table_get", { table: "Contact", key: "B0B0", bucket: null })).toEqual(["error", `host: the table Contact was named with no bucket: ${built}`]);
        expect(await h.call("contacts", "table_range", { table: "Contact", page: first, bucket: null })).toEqual(["error", `host: the table Contact was named with no bucket: ${built}`]);
        expect(await h.call("contacts", "table_apply", { writes: [write("Contact", "B0B0", "11")], buckets: null })).toEqual(["error", `host: the table Contact was named with no bucket: ${built}`]);
        // Nothing was kept by the refused write.
        expect(await h.call("contacts", "table_get", { table: "Contact", key: "B0B0", bucket: "shared" })).toEqual(["ok", null]);
        expect(await h.call("contacts", "table_get", { table: "Contact", key: "B0B0", bucket: "local" })).toEqual([
            "error",
            "host: the table Contact is kept in the shared bucket and was named as local: a table has one bucket",
        ]);
    });
});

describe("two hosts that run one plugin over the same rows", () => {
    const CONTACT = [{ table: "Contact", bucket: "shared" }];

    it("a write one kept is told to the other's instance of that plugin by its broker, with the table and the keys; not to the one that wrote, nor to another plugin", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = made(kept, air);
        const two = made(kept, air);
        await one.host.plugin("contacts");
        await two.host.plugin("contacts");
        await two.host.plugin("chat");
        // The other's plugins have read their tables (chat has one of the same name).
        await two.call("contacts", "table_range", { table: "Contact", page: first, bucket: "shared" });
        await two.call("chat", "table_range", { table: "Contact", page: first, bucket: "shared" });
        expect(await one.call("contacts", "table_apply", { writes: [write("Contact", "B0B0", "11"), write("Contact", "CA01", "22")], buckets: CONTACT })).toEqual(["ok", true]);
        expect(two.changed).toEqual([["contacts", "Contact", ["B0B0", "CA01"]]]);
        expect(one.changed).toEqual([]);
        // The one that was told reads the row by its own call, where the first kept it.
        expect(await two.call("contacts", "table_get", { table: "Contact", key: "CA01", bucket: "shared" })).toEqual(["ok", "22"]);
    });

    it("what the plugin then answers its page's live query is handed to the page: no reload and nothing asked on a timer", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = made(kept, air);
        const two = made(kept, air);
        await one.host.plugin("contacts");
        const view = await two.page("contacts");
        two.host.live(view.channel, 7, new Uint8Array([1]));
        await turns();
        await two.call("contacts", "table_range", { table: "Contact", page: first, bucket: "shared" });
        // The plugin, told, answers its open query again (as the broker's outcome says).
        two.answer.outcome = () =>
            ({ ...nothing, error: null, request: 0, outside: [{ to: "contacts/view", from: "contacts", inReplyTo: two.opened[0], method: "next", json: "null", live: { block: 3, pending: false, followed: true, answer: new Uint8Array([9, 9]) } }] }) as unknown as Outcome;
        expect(view.got.filter((payload) => payload.kind === "live")).toEqual([]);
        await one.call("contacts", "table_apply", { writes: [write("Contact", "B0B0", "11")], buckets: CONTACT });
        expect(two.changed).toEqual([["contacts", "Contact", ["B0B0"]]]);
        expect(view.got.filter((payload) => payload.kind === "live")).toEqual([{ kind: "live", id: 7, block: 3, pending: false, followed: true, answer: new Uint8Array([9, 9]) }]);
    });

    it("the host's own table under an app's name is no table of the plugin's: its plugin is told nothing of it", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = made(kept, air);
        const two = made(kept, air);
        await two.host.plugin("key-roots");
        // Both hosts keep their own marks there (publications.ts), and the other's plugin has read a table of its own.
        const marks = [{ table: MARKS_TABLE, bucket: MARKS_BUCKET }];
        await two.tables.get("key-roots", MARKS_TABLE, "AA", MARKS_BUCKET);
        await two.call("key-roots", "table_range", { table: "AccountKey", page: first, bucket: "shared" });
        expect(await one.tables.apply("key-roots", [write(MARKS_TABLE, "AA", "11")], marks)).toBe(true);
        expect(await one.tables.apply("key-roots", [write("AccountKey", "B0B0", "22")], [{ table: "AccountKey", bucket: "shared" }])).toBe(true);
        expect(two.changed).toEqual([["key-roots", "AccountKey", ["B0B0"]]]);
    });

    it("a host that ended is told nothing more: it stopped listening for each plugin it ran", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = made(kept, air);
        const two = made(kept, air);
        await one.host.plugin("contacts");
        await two.host.plugin("contacts");
        await two.host.plugin("chat");
        await two.call("contacts", "table_range", { table: "Contact", page: first, bucket: "shared" });
        expect(two.stops()).toBe(0);
        two.host.end();
        expect(two.stops()).toBe(2);
        await one.call("contacts", "table_apply", { writes: [write("Contact", "B0B0", "11")], buckets: CONTACT });
        expect(two.changed).toEqual([]);
    });

    it("nor a host that ended while a plugin of its was still starting: the listener made for it is stopped at once", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = made(kept, air);
        const two = made(kept, air);
        await one.host.plugin("contacts");
        // The plugin's file is still loading when the host ends.
        const starting = two.host.plugin("contacts");
        two.host.end();
        expect(two.stops()).toBe(0);
        await starting;
        expect(two.stops()).toBe(1);
        // (The table is one this store was named: a listener that was left would be told of it.)
        await two.tables.get("contacts", "Contact", "B0B0", "shared");
        await one.call("contacts", "table_apply", { writes: [write("Contact", "B0B0", "11")], buckets: CONTACT });
        expect(two.changed).toEqual([]);
    });
});

// A HOST STARTS AN APP'S NEWER PLUGIN FILE IN THE PLACE OF THE ONE THAT RUNS when a page of the app connects and the
// node gives another file, and stops giving an app's module anything when the node says the app has none any more
// (gofractally/psibase#2705: host.ts `fresh`, `run`, `gone`; host-plugin-updated.test.ts). The host listens for an
// APP, whichever instance of its plugin runs; and a plugin that runs in the place of another names the buckets of its
// tables anew, as in the terminal host (rust/clpsi `module_changed`).
describe("a plugin that the host started in the place of another, over the same rows", () => {
    const CONTACT = [{ table: "Contact", bucket: "shared" }];
    const stale = (got: Payload[]) => got.some((payload) => payload.kind === "state" && payload.state.status === "stale");
    const oneBucket = (table: string, kept: string, named: string) => ["error", `host: the table ${table} is kept in the ${kept} bucket and was named as ${named}: a table has one bucket`];

    it("is told once of a write another host kept, not once for each start there was", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = made(kept, air);
        const node = { serves: new Map([["contacts", 1]]) as Served };
        const two = made(kept, air, "alice", node);
        await one.host.plugin("contacts");
        await two.page("contacts");
        await until(() => two.started.length === 1, "the app's plugin is started");
        // The app was upgraded on the network; a second page of it connects.
        node.serves.set("contacts", 2);
        await two.page("contacts");
        await until(() => two.started.length === 2, "the app's new plugin is started in the place of the one that ran");
        await two.call("contacts", "table_range", { table: "Contact", page: first, bucket: "shared" });
        await one.call("contacts", "table_apply", { writes: [write("Contact", "B0B0", "11")], buckets: CONTACT });
        expect(two.changed).toEqual([["contacts", "Contact", ["B0B0"]]]);
    });

    it("an app that has no client plugin on the network any more is told nothing more; once it has one again, that one names its tables anew and is told", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = made(kept, air);
        const node = { serves: new Map([["contacts", 1]]) as Served };
        const two = made(kept, air, "alice", node);
        await one.host.plugin("contacts");
        const before = await two.page("contacts");
        await until(() => two.started.length === 1, "the app's plugin is started");
        await two.call("contacts", "table_range", { table: "Contact", page: first, bucket: "shared" });
        // The app's site has no client plugin any more; a second page of it connects, and the page that was open is told.
        node.serves.delete("contacts");
        await two.page("contacts");
        await until(() => stale(before.got), "the page that was open is told the app has no plugin any more");
        await one.call("contacts", "table_apply", { writes: [write("Contact", "B0B0", "11")], buckets: CONTACT });
        expect([two.stops(), two.changed]).toEqual([1, []]);
        // The app has a client plugin again; a third page connects, and the host starts it. Its build says the other
        // word for the table: it is taken, and the row is the one that was kept.
        node.serves.set("contacts", 3);
        await two.page("contacts");
        await until(() => two.started.length === 2, "the app's plugin is started again");
        expect(await two.call("contacts", "table_get", { table: "Contact", key: "B0B0", bucket: "local" })).toEqual(["ok", "11"]);
        await one.call("contacts", "table_apply", { writes: [write("Contact", "CA01", "22")], buckets: CONTACT });
        expect(two.changed).toEqual([["contacts", "Contact", ["CA01"]]]);
    });

    it("names the buckets of its tables anew: a table its new build moved to the other bucket is taken, with the rows it had; another app's tables stay held to their words", async () => {
        const node = { serves: new Map([["contacts", 1], ["chat", 1]]) as Served };
        const h = made(memoryBackend(), hub(), "alice", node);
        await h.page("contacts");
        await h.page("chat");
        await until(() => h.started.length === 2, "both apps' plugins are started");
        await h.call("contacts", "table_apply", { writes: [write("Asked", "07", "22")], buckets: [{ table: "Asked", bucket: "local" }] });
        await h.call("chat", "table_get", { table: "Device", key: "07", bucket: "local" });
        // Contacts was upgraded on the network; a second page of it connects.
        node.serves.set("contacts", 2);
        await h.page("contacts");
        await until(() => h.started.length === 3, "contacts' new plugin is started in the place of the one that ran");
        expect(await h.call("contacts", "table_get", { table: "Asked", key: "07", bucket: "shared" })).toEqual(["ok", "22"]);
        expect(await h.call("chat", "table_get", { table: "Device", key: "07", bucket: "shared" })).toEqual(oneBucket("Device", "local", "shared"));
    });

    it("a newer file that does not start changes nothing: the plugin that ran still runs, held to the buckets it named", async () => {
        const node = { serves: new Map([["contacts", 1]]) as Served };
        const h = made(memoryBackend(), hub(), "alice", node);
        await h.page("contacts");
        await until(() => h.started.length === 1, "the app's plugin is started");
        await h.call("contacts", "table_get", { table: "Asked", key: "07", bucket: "local" });
        // What the app's site serves now is no client plugin; a second page connects and is told so.
        node.serves.set("contacts", "broken");
        const after = await h.page("contacts");
        await until(() => stale(after.got), "the page that connected is told the new file does not start");
        expect(await h.call("contacts", "table_get", { table: "Asked", key: "07", bucket: "shared" })).toEqual(oneBucket("Asked", "local", "shared"));
    });
});
