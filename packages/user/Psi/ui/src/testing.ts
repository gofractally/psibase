// What the page's tests share: the bytes the plugin's own tests wrote
// (fixtures/, kept by ../../client-plugin/tests/live.rs), and a plugin
// played at its handle: it records the live queries opened and the calls
// made, and the test hands the queries their items.
import type { ClientPluginState, LiveItem } from "@psibase/common-lib";
import fs from "node:fs";
import path from "node:path";

import type { PsiPlugin } from "./plugin";

export const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
export const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

export type Opened = { query: Uint8Array; onItem: (item: LiveItem) => void; onEnd?: (error?: string) => void; stopped: boolean };

export const stub = (user = "alice") => {
    const opened: Opened[] = [];
    const calls: { method: string; args: unknown }[] = [];
    const sessions: (() => void)[] = [];
    let tellState: ((state: ClientPluginState) => void) | undefined;
    const state = (): ClientPluginState => ({ status: "live", reason: "", user, service: "psi", session: 1 });
    const made = {
        opened,
        calls,
        /** How a call is answered: a test sets it to refuse, or to wait. */
        answer: (async () => "ab".repeat(32)) as (method: string, args: unknown) => Promise<unknown>,
        plugin: undefined as unknown as PsiPlugin,
        /** The open (not stopped) query whose request is the fixture `<name>.request`. */
        of: (name: string) => {
            const want = hex(fixture(`${name}.request`));
            const found = opened.filter((o) => !o.stopped && hex(o.query) === want);
            if (found.length !== 1) throw new Error(`${found.length} open queries are ${name}`);
            return found[0];
        },
        /** Hands the query `name` the plugin's recorded answer `answer`. */
        say: (name: string, answer = name, more: Partial<LiveItem> = {}) => made.of(name).onItem({ block: 40, pending: false, followed: true, answer: fixture(`${answer}.answer`), ...more }),
        /** The plugin ends the query `name`, with these words. */
        end: (name: string, error?: string) => {
            const query = made.of(name);
            query.stopped = true;
            query.onEnd?.(error);
        },
        /** Another account is signed in (or nobody: ""). */
        signIn: (who: string) => {
            user = who;
            tellState?.(state());
        },
        /** The session is over: what was read is void. */
        endSession: () => sessions.forEach((tell) => tell()),
    };
    made.plugin = {
        call: (method: string, args: unknown) => {
            calls.push({ method, args });
            return made.answer(method, args);
        },
        live: (query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void) => {
            const entry: Opened = { query, onItem, onEnd, stopped: false };
            opened.push(entry);
            return () => {
                entry.stopped = true;
            };
        },
        state,
        onState: (handler: (state: ClientPluginState) => void) => {
            tellState = handler;
            handler(state());
            return () => undefined;
        },
        onSession: (handler: () => void) => {
            sessions.push(handler);
            return () => undefined;
        },
    } as unknown as PsiPlugin;
    return made;
};
