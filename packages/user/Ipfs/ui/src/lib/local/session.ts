// Building in the browser. The commands are the ones a provider would run
// (same compilers, same command lines, same folder layout), run here in a
// worker over files kept in memory. What they make stays in the page until
// the user saves it to their home.

import { siblingUrl } from "@psibase/common-lib";

import { type Toolbox, commands, names } from "../build";
import type { Reply, Request } from "./worker";

/** Each request's own fields, without the number the session gives it. */
type Ask = Request extends infer R ? (R extends { id: number } ? Omit<R, "id"> : never) : never;

export interface LocalFile {
    path: string;
    bytes: Uint8Array;
}

export interface Ran {
    exitCode: number;
    /** Time the command itself ran */
    ms: number;
    /** Time fetching and preparing the program before it could run */
    loadMs: number;
    console: string;
    written: { path: string; size: number }[];
    /** What the command read from the node, on demand */
    fetched: number;
    requests: number;
}

/** A folder in memory, in a worker, to run commands over. */
export class LocalSession {
    private worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    private next = 1;
    private waiting = new Map<number, { settle: (r: Reply) => void; console: string; say?: (t: string) => void }>();

    constructor() {
        this.worker.onmessage = (event: MessageEvent<Reply>) => {
            const reply = event.data;
            const wait = this.waiting.get(reply.id);
            if (!wait) return;
            if (reply.type === "console") wait.console += reply.text;
            else if (reply.type === "note") wait.say?.(reply.text);
            else {
                this.waiting.delete(reply.id);
                wait.settle(reply);
            }
        };
    }

    private ask(request: Ask, say?: (t: string) => void) {
        const id = this.next++;
        return new Promise<{ reply: Reply; console: string }>((resolve, reject) => {
            const entry = {
                console: "",
                say,
                settle: (reply: Reply) =>
                    reply.type === "error"
                        ? reject(new Error(reply.message))
                        : resolve({ reply, console: entry.console }),
            };
            this.waiting.set(id, entry);
            this.worker.postMessage({ ...request, id } as Request);
        });
    }

    /** Starts from the directory `home`, with `mounts` beside it. */
    async open(home: string, mounts: { path: string; root: string }[]) {
        await this.ask({ type: "open", store: siblingUrl(null, "x-ipfs"), home, mounts });
    }

    async run(program: { cid?: string; path?: string }, args: string[], say?: (t: string) => void): Promise<Ran> {
        const { reply, console } = await this.ask({ type: "run", program, args }, say);
        if (reply.type !== "ran") throw new Error("unexpected reply");
        return { ...reply, console };
    }

    async read(path: string): Promise<Uint8Array> {
        const { reply } = await this.ask({ type: "read", path });
        if (reply.type !== "file") throw new Error("unexpected reply");
        return reply.bytes;
    }

    close() {
        this.worker.terminate();
    }
}

const seconds = (ms: number) => `${(ms / 1000).toFixed(2)} s`;

const report = (what: string, ran: Ran, say: (t: string) => void) => {
    if (ran.console.trim()) say(ran.console.trimEnd());
    say(
        `${what}: ${seconds(ran.ms)} in this browser` +
            (ran.loadMs > 50 ? `, after ${seconds(ran.loadMs)} getting the program ready` : "") +
            (ran.requests ? `; read ${ran.requests} files (${(ran.fetched / 1e6).toFixed(1)} MB) from the node` : ""),
    );
    if (ran.exitCode !== 0) throw new Error(`${what} failed with status ${ran.exitCode}`);
};

/**
 * Compiles and links the source at `path` of the home `root` in this
 * browser. Returns the session (so the program can be run in it) and the
 * files the build made, which exist nowhere else.
 */
export const compileHere = async (
    tools: Toolbox,
    root: string,
    path: string[],
    say: (t: string) => void,
    reuse?: LocalSession | null,
    service = false,
): Promise<{ session: LocalSession; program: string; files: LocalFile[] }> => {
    const n = names(path);
    // The same worker again if there is one: it has the compilers ready.
    // Opening starts its folder afresh from the home.
    const session = reuse ?? new LocalSession();
    try {
        await session.open(root, [{ path: "/tools", root: tools.root }]);
        const program = (name: string) => ({ cid: tools.programs.get(name)!.cid });
        if (service) {
            say(`Compiling ${n.file} as a psibase service, in this browser`);
            report("clang", await session.run(program("clang.wasm"), commands.service(n.at(n.file), n.at(n.object)), say), say);
            say(`Linking ${n.out}`);
            report("wasm-ld", await session.run(program("wasm-ld.wasm"), commands.linkService(n.at(n.object), n.at(n.out)), say), say);
        } else if (n.rust) {
            say(`Compiling ${n.file} with rustc, in this browser`);
            const first = await session.run(program("rustc.wasm"), commands.rustc(n.at(n.file), n.at(n.objects)), say);
            report("rustc", first, say);
            const objs = first.written.filter((f) => f.path.endsWith(".o")).map((f) => "/" + f.path);
            if (objs.length === 0) throw new Error("rustc made no object files");
            say(`Linking ${n.out}`);
            report("wasm-ld", await session.run(program("wasm-ld.wasm"), commands.linkRust(tools, objs, n.at(n.out)), say), say);
        } else {
            say(`Compiling ${n.file} with clang, in this browser`);
            report("clang", await session.run(program("clang.wasm"), commands.clang(n.at(n.file), n.at(n.object), n.cxx), say), say);
            say(`Linking ${n.out}`);
            report("wasm-ld", await session.run(program("wasm-ld.wasm"), commands.linkC(n.at(n.object), n.at(n.out), n.cxx), say), say);
        }
        const out = n.rel(n.out);
        return { session, program: out, files: [{ path: out, bytes: await session.read(out) }] };
    } catch (e) {
        session.close();
        throw e;
    }
};
