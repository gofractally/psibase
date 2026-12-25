// `cli-host.wasm`, driven: the terminal's session (packages/user/Cli/host),
// which is clpsi's own screen code and a port of its navigation. This file
// is mechanics only: it copies bytes between the shell and the views it
// numbers, and hands the page what the shell says to do.
import type { Module } from "./module";

/** Something the page must do: packages/user/Cli/host/src/shell.rs `Cmd`. */
export type Cmd = { c: string; id: number; app: string; method: string; args: string };
/** What came of one input: what to write to the terminal, and what to do. */
export type Outcome = { ansi: string; cmds: Cmd[]; log: string[] };

/** Every member of an input, as the shell reads it (those that do not apply: empty or zero). */
const BLANK = {
    t: "", app: "", id: 0, ok: false, text: "", name: "", code: "", ctrl: false, alt: false, kind: "",
    x: 0, y: 0, cols: 0, rows: 0, member: 0, contract: 0, block: 0, pending: false, followed: false,
    user: "", network: "", chain: "", apps: [] as string[], accounts: [] as string[],
};
export type Input = Partial<typeof BLANK> & { t: string };

export interface Shell {
    /** Numbers a started view for the shell (`loaded`'s `member`). */
    add(view: Module): number;
    input(event: Input): Outcome;
}

export const startShell = async (wasm: BufferSource, log: (line: string) => void): Promise<Shell> => {
    const views: Module[] = [];
    // (Set once the shell is instantiated: its imports read it only when it runs.)
    // eslint-disable-next-line prefer-const
    let exports: { memory: WebAssembly.Memory; alloc(len: number): number; sent(ptr: number, len: number): void; input(ptr: number, len: number): bigint };
    const read = (ptr: number, len: number) => new Uint8Array(exports.memory.buffer, ptr >>> 0, len >>> 0).slice();
    const write = (bytes: Uint8Array) => {
        const ptr = exports.alloc(bytes.length);
        new Uint8Array(exports.memory.buffer, ptr, bytes.length).set(bytes);
        return ptr;
    };
    const { instance } = await WebAssembly.instantiate(wasm, {
        host: {
            deliver: (member: number, ptr: number, len: number) => {
                const view = views[member];
                if (!view) return 1;
                let sent: Uint8Array[];
                try {
                    sent = view.deliver(read(ptr, len));
                } catch (e) {
                    log(`[${view.name}] ${String((e as Error)?.message ?? e)}`);
                    return 1;
                }
                for (const envelope of sent) exports.sent(write(envelope), envelope.length);
                return 0;
            },
            log: (ptr: number, len: number) => log(new TextDecoder().decode(read(ptr, len))),
        },
    });
    exports = instance.exports as typeof exports;
    return {
        add(view) {
            views.push(view);
            return views.length - 1;
        },
        input(event) {
            const bytes = new TextEncoder().encode(JSON.stringify({ ...BLANK, ...event }));
            const out = exports.input(write(bytes), bytes.length);
            const text = new TextDecoder().decode(read(Number(out >> 32n), Number(out & 0xffff_ffffn)));
            const outcome = JSON.parse(text) as Outcome;
            for (const line of outcome.log) log(line);
            return outcome;
        },
    };
};
