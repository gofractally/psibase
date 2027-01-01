import fs from "node:fs";
import path from "node:path";

import type { BlockLog, HostState, LiveAnswer } from "@/lib/block-log";
import type { Clock } from "@/store/live-chain";

export const fixture = (name: string) =>
    new Uint8Array(
        fs.readFileSync(path.resolve(__dirname, "../fixtures", `${name}.bin`)),
    );

export const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

export const idOf = (blockNum: number, branch: string) =>
    blockNum.toString(16).padStart(8, "0").toUpperCase() + branch.repeat(28);

interface Opened {
    query: Uint8Array;
    onItem: (item: LiveAnswer) => void;
    onEnd?: (error?: string) => void;
    stopped: boolean;
}

export const playedPlugin = (answers: Uint8Array[] = []) => {
    const opened: Opened[] = [];
    const calls: Uint8Array[] = [];
    const told: {
        state?: (state: HostState) => void;
        session?: () => void;
    } = {};
    const plugin: BlockLog = {
        call: async (_method, args) => {
            calls.push(args.query);
            const answer = answers.shift();
            if (!answer) throw new Error("the node is not answering");
            return answer;
        },
        live: (query, onItem, onEnd) => {
            const entry: Opened = { query, onItem, onEnd, stopped: false };
            opened.push(entry);
            return () => {
                entry.stopped = true;
            };
        },
        onState: (handler) => {
            told.state = handler;
            handler({ status: "starting", reason: "" });
            return () => {
                told.state = undefined;
            };
        },
        onSession: (handler) => {
            told.session = handler;
            return () => {
                told.session = undefined;
            };
        },
    };
    const item = (name: string, block: number): LiveAnswer => ({
        block,
        pending: false,
        followed: true,
        answer: fixture(name),
    });
    return { plugin, opened, calls, told, item };
};

export const playedClock = (start: number) => {
    let now = start;
    let last = 0;
    let timers: { id: number; at: number; fire: () => void }[] = [];
    const clock: Clock = {
        now: () => now,
        setTimeout: (fire, ms) => {
            timers.push({ id: ++last, at: now + ms, fire });
            return last;
        },
        clearTimeout: (id) => {
            timers = timers.filter((timer) => timer.id !== id);
        },
    };
    const advance = (ms: number) => {
        now += ms;
        const due = timers.filter((timer) => timer.at <= now);
        timers = timers.filter((timer) => timer.at > now);
        due.forEach((timer) => timer.fire());
    };
    return { clock, advance, armed: () => timers.length };
};
