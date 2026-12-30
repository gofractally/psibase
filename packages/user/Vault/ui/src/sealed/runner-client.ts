import { VaultError } from "../core";
import type { FromRunner, Offered, ToRunner } from "./runner-core";

export const READY_MS = 10_000;
export const ANSWER_MS = 10_000;

export interface RunnerDoor {
    make(port: MessagePort): void;
    drop(): void;
}

type Answered = Exclude<FromRunner, { ready: true }>;
type Refused = Extract<Answered, { ok: false }>;
type Asked = ToRunner extends infer One ? (One extends ToRunner ? Omit<One, "n"> : never) : never;

interface Runner {
    port: MessagePort;
    ready: Promise<void>;
    waiting: Map<number, { answered: (said: Answered) => void; gone: (why: Error) => void }>;
    stop: (why: Error) => void;
}

let door: RunnerDoor | undefined;
let runner: Runner | undefined;
let turn: Promise<unknown> = Promise.resolve();
let asked = 0;

const stopped = () => new Error("the sealed runner was stopped");

export const dropRunner = () => {
    const was = runner;
    if (!was) return;
    runner = undefined;
    was.port.onmessage = null;
    was.port.close();
    door?.drop();
    was.stop(stopped());
    for (const { gone } of was.waiting.values()) gone(stopped());
    was.waiting.clear();
};

export const setRunnerDoor = (next: RunnerDoor | undefined) => {
    dropRunner();
    door = next;
};

const make = (): Runner => {
    if (!door) throw new Error("sealed modules are not run here");
    const channel = new MessageChannel();
    let started!: () => void;
    let stop!: (why: Error) => void;
    const ready = new Promise<void>((resolve, reject) => {
        started = resolve;
        stop = reject;
    });
    ready.catch(() => undefined);
    const made: Runner = { port: channel.port1, ready, waiting: new Map(), stop: (why) => (clearTimeout(timer), stop(why)) };
    const timer = setTimeout(() => {
        stop(new Error("the sealed runner did not start"));
        if (runner === made) dropRunner();
    }, READY_MS);
    channel.port1.onmessage = (event: MessageEvent<FromRunner>) => {
        const said = event.data;
        if ("ready" in said) {
            clearTimeout(timer);
            return started();
        }
        const waiting = made.waiting.get(said.n);
        made.waiting.delete(said.n);
        waiting?.answered(said);
    };
    door.make(channel.port2);
    return made;
};

const tookTooLong = () => new VaultError("invalid-input", `the module did not answer within ${ANSWER_MS / 1000} seconds, and was stopped`, { reason: "module-failed" });

/** Safety: one request is with the runner at a time, and a runner that does not answer in time is destroyed with everything in it. */
const ask = (message: Asked, transfer: Transferable[]): Promise<Answered> => {
    const answered = turn.then(async () => {
        const using = (runner ??= make());
        await using.ready;
        if (runner !== using) throw stopped();
        return new Promise<Answered>((resolve, reject) => {
            const n = ++asked;
            const timer = setTimeout(() => {
                using.waiting.delete(n);
                if (runner === using) dropRunner();
                reject(tookTooLong());
            }, ANSWER_MS);
            using.waiting.set(n, {
                answered: (said) => (clearTimeout(timer), resolve(said)),
                gone: (why) => (clearTimeout(timer), reject(why)),
            });
            using.port.postMessage({ ...message, n }, transfer);
        });
    });
    turn = answered.catch(() => undefined);
    return answered;
};

const refusal = (said: Refused) => new VaultError("invalid-input", said.message, { reason: said.reason, ...(said.code === undefined ? {} : { code: said.code }), ...said.library });

export const prepareModule = async (hash: string, module?: Uint8Array, libraries: Offered[] = []): Promise<void> => {
    const said = await ask({ op: "prepare", hash, module, libraries }, [...(module ? [module.buffer] : []), ...libraries.map((library) => library.module.buffer)]);
    if (!said.ok) throw refusal(said);
};

export const runModule = async (hash: string, method: string, input: Uint8Array): Promise<Uint8Array> => {
    const said = await ask({ op: "run", hash, method, input }, [input.buffer]);
    if (!said.ok) throw refusal(said);
    if (!said.output) throw new VaultError("invalid-input", "the module gave no answer", { reason: "module-failed" });
    return said.output;
};
