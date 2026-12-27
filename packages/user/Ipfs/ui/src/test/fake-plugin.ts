// The client plugin, mocked at its API (../lib/plugin.ts): a small store
// of folders in memory that answers as the plugin does and writes down
// every call it was given, so that a test can say what the page asked.
import type { ClientPluginState } from "@psibase/common-lib";

import type { AppFolder, Cost, Entry, Events, FilesPlugin, GrantRequest, Methods, Opened, Upload } from "@/lib/plugin";

import { fromHex, toHex } from "@psibase/host-stores";
import { accountName, accountNumberFromString } from "@shared/lib/account-codec";
import { join, nameOf, namesOf, parentOf } from "@/lib/words";

type Node = { kind: "file"; bytes: Uint8Array } | { kind: "folder" };
export type Call = { method: keyof Methods; args: Record<string, unknown> };

const TYPES: Record<string, string> = {
    html: "text/html",
    css: "text/css",
    js: "text/javascript",
    png: "image/png",
    mp4: "video/mp4",
    txt: "text/plain",
};

const sumOf = (bytes: Uint8Array) => {
    let sum = 0;
    for (const byte of bytes) sum = (sum * 31 + byte) >>> 0;
    return `b${bytes.length}x${sum.toString(16)}`;
};

/** The text of an account's number: the name where the number gives it back, `#…` where the name is hashed. */
const numberText = (account: string): string => accountName(accountNumberFromString(account)) || account;

export class FakePlugin implements FilesPlugin {
    calls: Call[] = [];
    /** `<account>:<path>` of every file and folder. */
    nodes = new Map<string, Node>();
    uploadsById = new Map<string, Upload & { bytes: Uint8Array[]; data?: Uint8Array }>();
    /** A method that fails once: with this text, as a plugin's failure; or with this error as it is (a reply the library made, with its fields). */
    failing = new Map<string, string | Error>();
    billed = false;
    /** The bytes one `upload_next` asks for. */
    step = 2 << 20;
    private opened: Opened = { account: "", path: "/", found: false, mine: false, site: false, id: "", block: 0, site_kept: "", site_shown: "" };
    private handlers: { [K in keyof Events]?: ((args: Events[K]) => void)[] } = {};
    private stateHandlers: ((state: ClientPluginState) => void)[] = [];
    private ids = 0;
    /** What each upload's file is called: its path, or the name it was begun with. */
    private named = new Map<string, string>();
    private downloads = new Map<string, Uint8Array>();
    /** `<account>:<path>` of the files that are stored compressed. */
    compressed = new Set<string>();
    /**
     * As the plugin: a file kept for pages and apps whose name matches this
     * (a test sets it; none by default) is stored compressed, here as half
     * its bytes (which the fake holds, as the plugin holds the compressed
     * bytes: the page sends none).
     */
    compresses = /^$/;
    /** The "Apps" list: what each app may store for the user and does. */
    apps: AppFolder[] = [];
    /** The questions that wait, by id. */
    asked = new Map<string, GrantRequest>();
    /** The apps the user said no to. */
    declined = new Set<string>();
    /** What each account's address shows: the id of the folder it published. None: it shows no pages. */
    published = new Map<string, string>();
    /**
     * The page is at the top of its own host: there a call that ended because another app has to ask the person
     * names a hop (`needs`). False: in the dock, where it names none.
     */
    ownHost = true;
    /** The hops the page handed back on the person's press (`proceed`), in order. */
    proceeded: string[] = [];
    /** `publish_site` waits for this, as the plugin waits while the person is asked. */
    waits: Promise<void> | null = null;

    constructor(public user = "alice") {}

    // ---- what a test puts there ----

    folder(account: string, path: string) {
        const names = namesOf(path);
        for (let i = 0; i <= names.length; i++)
            this.nodes.set(`${account}:/${names.slice(0, i).join("/")}`, { kind: "folder" });
        return this;
    }
    file(account: string, path: string, bytes: Uint8Array | number) {
        this.folder(account, parentOf(path));
        this.nodes.set(`${account}:${path}`, {
            kind: "file",
            bytes: typeof bytes === "number" ? new Uint8Array(bytes) : bytes,
        });
        return this;
    }
    /** An app's folder: granted by the user unless said otherwise. */
    app(app: string, with_: Partial<AppFolder> = {}) {
        this.apps.push({ app, granted: true, quota: 65536, used: 0, by_default: false, ended: false, tier: 0, ...with_ });
        return this;
    }
    /** A question that waits for the user. */
    asks(request: Partial<GrantRequest> & { id: string; app: string }) {
        this.asked.set(request.id, { origin: request.app, bytes: 65536, tier: 0, used: 0, ...request });
        return this;
    }
    /** The account's website is published as it is kept now: its address shows that folder from here on. */
    publishes(account: string) {
        this.published.set(numberText(account), this.kept(account));
        return this;
    }
    /** The id of the folder kept at `/site` of an account's files; empty: there is none. */
    kept(account: string) {
        return this.idOf(numberText(account), "/site");
    }
    /** As the plugin: the open folder was read again (the account's files changed, here or elsewhere). */
    filesChanged() {
        this.changed();
    }
    /** As the plugin: a grant or an app's folder changed. */
    appsChanged() {
        this.emit("apps_changed", {});
    }
    names(account: string, path: string) {
        return this.list(account, path).map((entry) => entry.name);
    }
    made(method: keyof Methods) {
        return this.calls.filter((call) => call.method === method).map((call) => call.args);
    }

    // ---- the plugin ----

    state(): ClientPluginState {
        return { status: "live", user: this.user, service: "ipfs", session: 1 } as unknown as ClientPluginState;
    }
    onState(handler: (state: ClientPluginState) => void) {
        this.stateHandlers.push(handler);
        handler(this.state());
        return () => {};
    }
    onSession() {
        return () => {};
    }
    proceed(need: { hop: string }) {
        this.proceeded.push(need.hop);
    }
    on<K extends keyof Events>(event: K, handler: (args: Events[K]) => void) {
        const list = (this.handlers[event] ??= []) as ((args: Events[K]) => void)[];
        list.push(handler);
        return () => {
            list.splice(list.indexOf(handler), 1);
        };
    }
    private emit<K extends keyof Events>(event: K, args: Events[K]) {
        for (const handler of [...(this.handlers[event] ?? [])]) handler(args);
    }

    private sizeOf(account: string, path: string): number {
        const node = this.nodes.get(`${account}:${path}`);
        if (!node) return 0;
        if (node.kind === "file") return node.bytes.length;
        return this.list(account, path).reduce((sum, entry) => sum + Number(entry.size), 0);
    }
    private list(account: string, path: string): Entry[] {
        const prefix = `${account}:${path === "/" ? "" : path}/`;
        const out: Entry[] = [];
        for (const [key, node] of this.nodes) {
            if (!key.startsWith(prefix) || key === `${account}:/`) continue;
            const name = key.slice(prefix.length);
            if (name === "" || name.includes("/")) continue;
            const at = join(path, name);
            out.push({
                name,
                kind: node.kind,
                size: this.sizeOf(account, at),
                content_type: node.kind === "file" ? (TYPES[name.split(".").pop() ?? ""] ?? "application/octet-stream") : "",
                handle: node.kind === "file" ? sumOf(node.bytes) : `folder-${at}`,
                encoding: node.kind === "file" && this.compressed.has(`${account}:${at}`) ? "br" : "",
            });
        }
        return out.sort((a, b) => (a.name < b.name ? -1 : 1));
    }
    /** A folder's id: other names or other bytes anywhere in it, another id (as a content id is). */
    private idOf(account: string, path: string): string {
        if (this.nodes.get(`${account}:${path}`)?.kind !== "folder") return "";
        const prefix = `${account}:${path === "/" ? "" : path}/`;
        const inside = [...this.nodes]
            .filter(([key]) => key.startsWith(prefix))
            .map(([key, node]) => `${key.slice(prefix.length)}=${node.kind === "file" ? sumOf(node.bytes) : "/"}`)
            .sort();
        return `site-${sumOf(new TextEncoder().encode(inside.join("\n")))}`;
    }
    /**
     * As the plugin reads them with every folder of the site that is there: what is kept at `/site`, and what
     * the account's address shows, which is what was published and is read from no path.
     */
    private siteOf(account: string, path: string, found: boolean) {
        const site = path === "/site" || path.startsWith("/site/");
        const read = site && found;
        return {
            site,
            site_kept: read ? this.idOf(account, "/site") : "",
            site_shown: read ? (this.published.get(account) ?? "") : "",
        };
    }
    private changed() {
        this.emit("folder_changed", { account: this.opened.account, path: this.opened.path });
    }
    private moveAll(from: string, to: string, keep: boolean) {
        const user = this.user;
        for (const [key, node] of [...this.nodes]) {
            const path = key.slice(user.length + 1);
            if (!key.startsWith(`${user}:`) || !(path === from || path.startsWith(`${from}/`))) continue;
            this.nodes.set(`${user}:${to}${path.slice(from.length)}`, node);
            if (!keep) this.nodes.delete(key);
        }
    }
    private grant(app: string, quota: number) {
        const folder = this.apps.find((one) => one.app === app);
        if (folder) Object.assign(folder, { granted: true, quota, ended: false, by_default: false });
        else this.app(app, { quota });
        this.declined.delete(app);
    }
    private remove(path: string) {
        for (const key of [...this.nodes.keys()])
            if (key === `${this.user}:${path}` || key.startsWith(`${this.user}:${path}/`)) this.nodes.delete(key);
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args: args as Record<string, unknown> });
        await Promise.resolve();
        const failure = this.failing.get(method);
        if (failure) {
            this.failing.delete(method);
            if (typeof failure !== "string") throw failure;
            const upload = this.uploadsById.get((args as { id?: string }).id ?? "");
            if (upload && (method === "upload_send" || method === "upload_next")) {
                upload.error = failure;
                this.emit("upload_changed", { id: upload.id });
            }
            // ANOTHER APP HAS TO ASK THE PERSON, as the library reports it: on a page at the top of its own host
            // the error names a hop (the supervisor's, opaque to the page); in the dock it names none.
            const needs = /^needs-user: ([a-z][a-z0-9-]*) ([A-Za-z0-9_-]+): /.exec(failure);
            throw Object.assign(
                new Error(failure),
                { source: "plugin" },
                needs && this.ownHost
                    ? { name: "ClientPluginError", needs: { app: needs[1], hop: `hop:${needs[1]}:${needs[2]}` } }
                    : {},
            );
        }
        const a = args as Record<string, never>;
        const answer = (value: unknown) => value as Methods[K]["result"];
        switch (method) {
            case "open_folder": {
                // As the plugin (`account_of`, `is_users`): the account it answers is THE TEXT OF THE NUMBER of the
                // one asked for, which for an account whose name is hashed is `#` and 13 characters and never the
                // name; and whose the files are is said by number.
                const account = numberText((a.account as string) || this.user);
                const path = `/${namesOf(a.path).join("/")}`;
                const found = this.nodes.get(`${account}:${path}`)?.kind === "folder";
                this.opened = {
                    account,
                    path,
                    found,
                    mine: account === numberText(this.user),
                    id: `folder-${path}`,
                    block: 1,
                    ...this.siteOf(account, path, found),
                };
                return answer({ ...this.opened });
            }
            case "folder": {
                const found = this.nodes.get(`${this.opened.account}:${this.opened.path}`)?.kind === "folder";
                return answer({
                    ...this.opened,
                    found,
                    ...this.siteOf(this.opened.account, this.opened.path, found),
                });
            }
            case "entries": {
                const entries = this.opened.found ? this.list(this.opened.account, this.opened.path) : [];
                return answer({
                    edges: entries.map((node) => ({ node, cursor: node.name })),
                    pageInfo: { hasNextPage: false },
                    block: 1,
                });
            }
            case "make_folder":
                this.folder(this.user, a.path);
                this.changed();
                return answer("tx");
            case "move_to":
                this.moveAll(a.from, a.to, false);
                this.changed();
                return answer("tx");
            case "copy_to":
                this.moveAll(a.from, a.to, true);
                this.changed();
                return answer("tx");
            case "unpin":
                this.remove(a.path);
                this.changed();
                return answer("tx");
            case "estimate_unpin": {
                if (!this.nodes.has(`${this.user}:${a.path}`)) return answer(null);
                const cost: Cost = { bytes: this.sizeOf(this.user, a.path) + 100, billed: this.billed, amount: "12345", complete: true };
                return answer(cost);
            }
            case "upload_begin": {
                const id = `upload-${++this.ids}`;
                this.uploadsById.set(id, {
                    id, path: a.path, size: a.size, tier: a.tier, state: "hashing",
                    hashed: 0, stored: 0, handle: "", error: "", bytes: [],
                    encoding: "", stored_size: a.size,
                });
                this.named.set(id, (a.path as string) || (a.name as string));
                this.emit("upload_changed", { id });
                return answer(id);
            }
            case "upload_hash": {
                const upload = this.uploadsById.get(a.id)!;
                upload.bytes.push(fromHex(a.bytes));
                const length = upload.bytes.reduce((sum, piece) => sum + piece.length, 0);
                upload.hashed = length;
                if (length >= Number(upload.size)) {
                    upload.data = new Uint8Array(length);
                    let at = 0;
                    for (const piece of upload.bytes) {
                        upload.data.set(piece, at);
                        at += piece.length;
                    }
                    upload.handle = sumOf(upload.data);
                    upload.state = "ready";
                    if (upload.tier === 1 && length >= 40 && this.compresses.test(this.named.get(upload.id) ?? "")) {
                        upload.encoding = "br";
                        upload.stored_size = Math.ceil(length / 2);
                    }
                }
                this.emit("upload_changed", { id: upload.id });
                return answer({ ...upload, bytes: undefined, data: undefined });
            }
            case "estimate_upload": {
                let bytes = 0;
                const have = new Set([...this.nodes.values()].map((node) => (node.kind === "file" ? sumOf(node.bytes) : "")));
                for (const id of a.uploads as string[]) {
                    const upload = this.uploadsById.get(id)!;
                    bytes += have.has(upload.handle) ? 40 : Number(upload.size) + 40;
                }
                return answer({ bytes, billed: this.billed, amount: String(bytes * 3), complete: true });
            }
            case "upload_next": {
                const upload = this.uploadsById.get(a.id)!;
                upload.error = "";
                if (Number(upload.stored) >= Number(upload.stored_size)) {
                    upload.state = "done";
                    if (upload.path) {
                        this.file(this.user, upload.path, upload.data!);
                        if (upload.encoding) this.compressed.add(`${this.user}:${upload.path}`);
                        else this.compressed.delete(`${this.user}:${upload.path}`);
                        this.changed();
                    }
                    this.emit("upload_changed", { id: upload.id });
                    return answer({ done: true, offset: 0, length: 0, held: false });
                }
                upload.state = "sending";
                this.emit("upload_changed", { id: upload.id });
                return answer({
                    done: false,
                    offset: Number(upload.stored),
                    length: Math.min(this.step, Number(upload.stored_size) - Number(upload.stored)),
                    held: upload.encoding === "br",
                });
            }
            case "upload_send": {
                const upload = this.uploadsById.get(a.id)!;
                const sent = fromHex(a.bytes);
                if (upload.encoding === "br") {
                    // The plugin holds a compressed file's bytes: the page gives none.
                    if (sent.length !== 0)
                        throw Object.assign(new Error("these are not bytes the upload asked for (this file is stored compressed: the app sends the bytes it holds)"), { source: "plugin" });
                    upload.stored = Math.min(Number(a.offset) + this.step, Number(upload.stored_size));
                    this.emit("upload_changed", { id: upload.id });
                    return answer({ ...upload, bytes: undefined, data: undefined });
                }
                const asked = upload.data!.subarray(a.offset, a.offset + sent.length);
                if (sent.length !== asked.length || sent.some((byte, i) => byte !== asked[i]))
                    throw Object.assign(new Error("these bytes are not the file that was hashed"), { source: "plugin" });
                upload.stored = Number(a.offset) + sent.length;
                this.emit("upload_changed", { id: upload.id });
                return answer({ ...upload, bytes: undefined, data: undefined });
            }
            case "upload_cancel":
                this.uploadsById.delete(a.id);
                this.emit("upload_changed", { id: a.id });
                return answer(null);
            case "upload": {
                const upload = this.uploadsById.get(a.id);
                return answer(upload ? { ...upload, bytes: undefined, data: undefined } : null);
            }
            case "uploads":
                return answer({
                    edges: [...this.uploadsById.values()].map((upload) => ({
                        node: { ...upload, bytes: undefined, data: undefined },
                        cursor: upload.id,
                    })),
                    pageInfo: { hasNextPage: false },
                    block: 0,
                });
            case "publish": {
                const files = a.files as { path: string; handle: string; encoding: string }[];
                this.remove(a.path);
                this.folder(this.user, a.path);
                for (const file of files) {
                    const upload = [...this.uploadsById.values()].find((u) => u.handle === file.handle && u.state === "done");
                    if (!upload) throw Object.assign(new Error(`${file.path} is not a stored file: upload it first`), { source: "plugin" });
                    this.file(this.user, join(a.path, file.path), upload.data!);
                    if (file.encoding === "br") this.compressed.add(`${this.user}:${join(a.path, file.path)}`);
                }
                this.changed();
                return answer("tx");
            }
            case "publish_site": {
                if (this.waits) await this.waits;
                // As the plugin: what is published is the folder it reads at `/site` now. The id it is handed is
                // what the page showed, and is only compared.
                const me = numberText(this.user);
                const kept = this.idOf(me, "/site");
                if (!kept)
                    throw Object.assign(new Error("There is no folder at /site of your files to publish."), { source: "plugin" });
                if ((a.folder as string) !== kept)
                    throw Object.assign(
                        new Error("The folder at /site of your files changed since it was shown here. Look at it again, then publish it."),
                        { source: "plugin" },
                    );
                this.published.set(me, kept);
                // (The plugin reads the open folder again when its transaction has ended.)
                this.changed();
                return answer("tx");
            }
            case "download_open": {
                const account = (a.account as string) || this.user;
                const node = this.nodes.get(`${account}:${a.path}`);
                if (!node || node.kind !== "file") return answer(null);
                const id = `download-${++this.ids}`;
                this.downloads.set(id, node.bytes);
                return answer({
                    id, handle: sumOf(node.bytes), size: node.bytes.length,
                    chunks: Math.max(1, Math.ceil(node.bytes.length / 1048576)),
                    content_type: TYPES[nameOf(a.path).split(".").pop() ?? ""] ?? "",
                    // (The fake keeps a compressed file's own bytes and hands them out as they are.)
                    encoding: this.compressed.has(`${account}:${a.path}`) ? "br" : "",
                });
            }
            case "download_chunk": {
                const bytes = this.downloads.get(a.id)!;
                return answer(toHex(bytes.subarray(a.index * 1048576, (a.index + 1) * 1048576)));
            }
            case "download_close":
                this.downloads.delete(a.id);
                return answer(null);
            case "app_folders":
                return answer(this.apps.map((folder) => ({ ...folder })));
            case "app_set_quota":
                this.grant(a.app, Number(a.quota));
                this.appsChanged();
                return answer("tx");
            case "app_end": {
                const folder = this.apps.find((one) => one.app === a.app);
                if (!folder) throw Object.assign(new Error(`${a.app as string} has no folder in your files`), { source: "plugin" });
                // The network's default, ended, stays listed (to give back); a grant of the user's own stays while it holds files.
                const used = a.delete ? 0 : folder.used;
                if (folder.by_default || Number(used) > 0)
                    Object.assign(folder, { granted: false, quota: 0, used, ended: folder.by_default });
                else this.apps.splice(this.apps.indexOf(folder), 1);
                this.appsChanged();
                return answer("tx");
            }
            case "grant_request": {
                const request = this.asked.get(a.id);
                return answer(request ? { ...request } : null);
            }
            case "grant_answer": {
                const request = this.asked.get(a.id);
                if (!request) throw Object.assign(new Error("that request is not waiting any more"), { source: "plugin" });
                if (a.allow) this.grant(request.app, Number(a.quota));
                else this.declined.add(request.app);
                this.asked.delete(a.id);
                this.appsChanged();
                return answer(null);
            }
            default:
                throw new Error(`the fake has no ${method}`);
        }
    }
}

/** A file of `size` bytes that are not all alike. */
export const fileOf = (name: string, size: number, seed = 1): File => {
    const bytes = new Uint8Array(size);
    for (let i = 0; i < size; i++) bytes[i] = (i * 31 + seed * 7) & 0xff;
    return new File([bytes], name);
};
