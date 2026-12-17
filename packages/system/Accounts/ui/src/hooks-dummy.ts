// THE DUMMY HOOKS: the contract of hooks.ts answered from memory, with
// nothing random and no clock of its own, for the mock build and the unit
// tests. It keeps the rules the plugin keeps where the page can see them:
// the check of a chosen file (in the plugin's own words: a test holds them
// to packages/system/Accounts/client-plugin/src/lib.rs), an answer that is
// kept, a trust that covers later requests, a request answered once.
import type { AccountsHooks, Asking, Changed, Chosen, ProgramState, Session, TrustedApp } from "./hooks";

/** The most bytes of a program (the plugin's MAX_CODE). */
export const MAX_CODE = 8 * 1024 * 1024;

/** The plugin's `question` and `always`. */
export const question = (app: string, account: string) => `Allow ${app} to replace the program of ${account}?`;
export const always = (app: string) => `Always trust ${app} for this`;

/** The plugin's refusals of a file, as far as the dummy tells files apart. */
export const PROBLEM = {
    empty: "There is no program to send: the file is empty.",
    large: (size: number) => `The program is too large: it is ${size} bytes, and a program is at most ${MAX_CODE} bytes.`,
    notProgram: "This file is not a WebAssembly program (magic header not detected).",
    component: "This file is not the program of a service: it is a WebAssembly component or has a part no core module has.",
    changed: "The file changed after you chose it. Choose it again.",
};

/** Why `bytes` are no program, as the dummy can tell: its first eight bytes. */
export const problemOf = (bytes: Uint8Array): string => {
    if (!bytes.length) return PROBLEM.empty;
    if (bytes.length > MAX_CODE) return PROBLEM.large(bytes.length);
    const magic = [0x00, 0x61, 0x73, 0x6d];
    if (bytes.length < 8 || magic.some((b, at) => bytes[at] !== b)) return PROBLEM.notProgram;
    // The version of a core module is 1, and its layer 0.
    if (bytes[4] !== 1 || bytes[5] !== 0 || bytes[6] !== 0 || bytes[7] !== 0) return PROBLEM.component;
    return "";
};

const toHex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const sha256 = async (bytes: Uint8Array) => toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource)));

/** A file of the device, as a chooser gives it to the dummy. */
export type DummyFile = { name: string; bytes: Uint8Array };

export type DummyOptions = {
    network?: string;
    /** The signed-in account; "": nobody. */
    user?: string;
    program?: ProgramState;
    requests?: Asking[];
    trusted?: TrustedApp[];
    /** The chooser: what the person picks when asked (null: nothing). */
    pick?: () => Promise<DummyFile | null>;
    /** The time, in seconds: fixed unless the caller moves it. */
    now?: () => number;
    /** Why sending a program fails; null: it does not. */
    sendFails?: (chosen: Chosen) => string | null;
    links?: AccountsHooks["links"];
};

/** The dummy, and what a test or the mock does to it from outside the page. */
export type Dummy = AccountsHooks & {
    /** Another app's plugin asks (as `set_code` of an app that is not trusted would); the request's id, or "" where it is trusted. */
    appAsks(app: string, account: string, size?: number): string;
    /** Brings a request to the front, as the client does when the plugin presents it. */
    present(id: string): void;
    signIn(user: string): void;
    /** Every call the page made that changes something, in order. */
    readonly did: string[];
    /** Every read the page made of an account's things, in order. */
    readonly reads: string[];
};

export const makeDummy = (options: DummyOptions = {}): Dummy => {
    const now = options.now ?? (() => 1_781_000_000);
    let session: Session = { ready: true, user: options.user ?? "alice", notice: "" };
    let program: ProgramState = options.program ?? { known: true, runs: false };
    let requests: Asking[] = [...(options.requests ?? [])];
    let trusted: TrustedApp[] = [...(options.trusted ?? [])];
    /** The files chosen so far, by handle: what `replaceProgram` reads again. */
    const files = new Map<number, DummyFile>();
    let nextHandle = 1;
    let nextRequest = 1;
    const did: string[] = [];
    const reads: string[] = [];

    const sessionHandlers = new Set<(session: Session) => void>();
    const changeHandlers = new Set<(what: Changed) => void>();
    const presentHandlers = new Set<(request: string) => void>();
    const listen = <T>(set: Set<T>, handler: T) => {
        set.add(handler);
        return () => void set.delete(handler);
    };
    const changed = (what: Changed) => changeHandlers.forEach((handler) => handler(what));

    return {
        did,
        reads,
        session: () => session,
        onSession: (handler) => {
            handler(session);
            return listen(sessionHandlers, handler);
        },
        network: async () => options.network ?? "psinet",

        program: async (account) => {
            reads.push(`program ${account}`);
            return program;
        },
        chooseProgram: async () => {
            const file = options.pick ? await options.pick() : null;
            if (!file) return null;
            const handle = nextHandle++;
            files.set(handle, file);
            const problem = problemOf(file.bytes);
            return {
                handle,
                name: file.name,
                size: file.bytes.length,
                // (A file larger than any program is not read.)
                code_hash: file.bytes.length > MAX_CODE ? "" : await sha256(file.bytes),
                problem,
            };
        },
        replaceProgram: async (account, chosen) => {
            did.push(`replace ${account} ${chosen.name}`);
            if (account !== session.user) throw new Error(`You are signed in as ${session.user}. Only ${account} can replace its own program: sign in as ${account} first.`);
            const file = files.get(Number(chosen.handle));
            if (!file || (await sha256(file.bytes)) !== chosen.code_hash) throw new Error(PROBLEM.changed);
            const problem = problemOf(file.bytes);
            if (problem) throw new Error(problem);
            const failure = options.sendFails?.(chosen);
            if (failure) throw new Error(failure);
            program = { known: true, runs: true, since: now() };
            changed("program");
        },

        requests: async () => {
            reads.push("requests");
            return [...requests];
        },
        pendingRequest: async (id) => requests.find((r) => r.id === id) ?? null,
        answerRequest: async (id, allow, forever) => {
            const request = requests.find((r) => r.id === id);
            did.push(`answer ${id} ${allow ? "allow" : "refuse"}${forever ? " always" : ""}`);
            if (!request) throw new Error("that request is not waiting any more");
            requests = requests.filter((r) => r.id !== id);
            if (allow && forever) {
                trusted = [...trusted.filter((t) => t.account !== request.account || t.app !== request.app), { account: request.account, app: request.app, since: now() }];
                changed("trusted");
            }
            changed("requests");
        },
        trusted: async () => {
            reads.push("trusted");
            return [...trusted];
        },
        distrust: async (account, app) => {
            did.push(`distrust ${account} ${app}`);
            trusted = trusted.filter((t) => t.account !== account || t.app !== app);
            changed("trusted");
        },

        onChange: (handler) => listen(changeHandlers, handler),
        onPresent: (handler) => listen(presentHandlers, handler),
        links: options.links ?? {
            signIn: () => "#sign-in",
            security: () => "#security-app",
            authority: () => "#authority-app",
        },

        appAsks: (app, account, size = 48_211) => {
            if (trusted.some((t) => t.account === account && t.app === app)) return "";
            const id = `request-${nextRequest++}`;
            requests = [
                ...requests,
                { id, app, account, code_hash: "5d".repeat(32), size, question: question(app, account), always: always(app), asked_at: now() },
            ];
            changed("requests");
            return id;
        },
        present: (id) => presentHandlers.forEach((handler) => handler(id)),
        signIn: (user) => {
            session = { ...session, user };
            sessionHandlers.forEach((handler) => handler(session));
        },
    };
};
