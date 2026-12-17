// THE DUMMY HOOKS: the contract of hooks.ts answered from memory, with
// nothing random and no clock of its own, for the mock build and the unit
// tests. It keeps the rules the plugin keeps where the page can see them:
// the check of a chosen file (in the plugin's own words: a test holds them
// to packages/system/Accounts/client-plugin/src/lib.rs), an answer that is
// kept, a trust that covers later requests, a request answered once.
import type {
    About,
    Access,
    AccountsHooks,
    Activity,
    Asking,
    Authority,
    Changed,
    Chosen,
    KeyType,
    Member,
    Outcome,
    Passkey,
    ProgramState,
    Recovery,
    Related,
    Session,
    Team,
    TrustedApp,
} from "./hooks";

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

// ------------------------------------------------------ the sample world
//
// THE OWNER'S MODEL, as data. An account has a MANAGER (day to day) and an
// OWNER (control), each a team: members that are people (accounts) or keys,
// and how much of their weight must approve. A change of either team needs
// the owner: where the person's own weight in the owner team is less than
// its threshold, the change waits for the others. Recovery is the owner's.

/** One account of the dummy's world. */
export type Sample = {
    about: Omit<About, "canEdit">;
    created: number;
    createdBy?: string;
    invitedBy?: string;
    kind: "person" | "program";
    /** The accounts whose person signs in to this one with their own passkey ("": nobody does). */
    passkeyOf: string;
    manager: Team;
    owner: Team;
    passkeys: Passkey[];
    keyType: string;
    recovery: Recovery;
    activity: Activity[];
    pending: Waiting[];
    program: ProgramState;
};
/** A change that waits, and what it does once enough have approved. */
type Waiting = { id: string; words: string; by: string; approved: string[]; asked_at: number; change: { manager?: Team; owner?: Team } };

/** The kinds of key the network provides. */
export const KEY_TYPES: Omit<KeyType, "current">[] = [
    { id: "standard", name: "Standard", words: "Works with every passkey and every device. What most people use." },
    { id: "p384", name: "P-384", words: "A longer key of the same family. A little slower to check." },
    { id: "quantum", name: "Quantum-safe", words: "Holds against the quantum computers of the future. Larger, and costs more to use." },
];

/** The time of the samples: 2026-06-09 10:13:20 UTC. */
export const NOW = 1_781_000_000;
const DAY = 86_400;
const person = (name: string, weight = 1): Member => ({ kind: "person", name, weight });
const key = (name: string, weight = 1): Member => ({ kind: "key", name, weight });
const one = (member: Member): Team => ({ members: [member], threshold: 1 });
const noRecovery: Recovery = { partner: "", waitDays: 7 };
const indirect = { passkeyOf: "", passkeys: [], keyType: "standard", recovery: noRecovery, activity: [] };

/** The sample accounts: a person, a company, an account in recovery, and one its creator still holds. */
export const sampleWorld = (): Record<string, Sample> => ({
    alice: {
        about: { displayName: "Alice Liddell", bio: "Curiouser and curiouser.", picture: "" },
        created: NOW - 400 * DAY,
        invitedBy: "bob",
        kind: "person",
        passkeyOf: "alice",
        manager: one(key("Alice's passkey")),
        owner: one(key("Alice's passkey")),
        passkeys: [
            { id: "pk-1", name: "iPhone", added: NOW - 400 * DAY, thisDevice: false },
            { id: "pk-2", name: "MacBook Air", added: NOW - 120 * DAY, thisDevice: true },
        ],
        keyType: "standard",
        recovery: { partner: "bob", waitDays: 7 },
        activity: [
            { at: NOW - 2 * 3600, what: "Signed in on MacBook Air" },
            { at: NOW - 3 * DAY, what: "Signed in on iPhone" },
            { at: NOW - 120 * DAY, what: "A passkey was added: MacBook Air" },
            { at: NOW - 390 * DAY, what: "bob became the recovery partner" },
        ],
        pending: [],
        program: { known: true, runs: false },
    },
    // A company: the CEO manages it, the board owns it.
    acme: {
        ...indirect,
        about: { displayName: "Acme Inc.", bio: "Everything a coyote needs.", picture: "" },
        created: NOW - 200 * DAY,
        createdBy: "alice",
        kind: "program",
        manager: one(person("carol")),
        owner: { members: [person("alice"), person("dave"), person("erin")], threshold: 2 },
        pending: [
            {
                id: "change-1",
                words: "Add @frank to Day to day",
                by: "dave",
                approved: ["dave"],
                asked_at: NOW - DAY,
                change: { manager: { members: [person("carol"), person("frank")], threshold: 1 } },
            },
        ],
        program: { known: true, runs: true, since: NOW - 60 * DAY },
    },
    // Alice's other account, with its own passkey; its recovery partner has started a recovery.
    liddell: {
        about: { displayName: "", bio: "", picture: "" },
        created: NOW - 90 * DAY,
        kind: "person",
        passkeyOf: "alice",
        manager: one(key("Liddell's passkey")),
        owner: one(key("Liddell's passkey")),
        passkeys: [{ id: "pk-1", name: "MacBook Air", added: NOW - 90 * DAY, thisDevice: true }],
        keyType: "p384",
        recovery: { partner: "bob", waitDays: 7, inProgress: { by: "bob", started: NOW - 5 * DAY + 4 * 3600, ends: NOW + 2 * DAY + 4 * 3600 } },
        activity: [
            { at: NOW - 5 * DAY + 4 * 3600, what: "bob started a recovery" },
            { at: NOW - 30 * DAY, what: "Signed in on MacBook Air" },
        ],
        pending: [],
        program: { known: true, runs: false },
    },
    // An account alice created: its creator owns and manages it until that is changed.
    teaparty: {
        ...indirect,
        about: { displayName: "", bio: "", picture: "" },
        created: NOW - 10 * DAY,
        createdBy: "alice",
        kind: "person",
        manager: one(person("alice")),
        owner: one(person("alice")),
        pending: [],
        program: { known: true, runs: false },
    },
});
/** People of the world that have no page here. */
const OTHERS = ["bob", "carol", "dave", "erin", "frank"];

const total = (team: Team) => team.members.reduce((sum, member) => sum + member.weight, 0);
const same = (a: Member, b: Member) => a.kind === b.kind && a.name === b.name;
const copy = (team: Team): Team => ({ threshold: team.threshold, members: team.members.map((member) => ({ ...member })) });
const only = (team: Team, name: string) => team.members.length === 1 && team.members[0].kind === "person" && team.members[0].name === name;
const among = (team: Team, name: string) => team.members.some((member) => member.kind === "person" && member.name === name);

/** A team in a line, for `did`: "alice:1,dave:1/2". */
export const teamWords = (team: Team) => `${team.members.map((member) => `${member.kind === "key" ? "key " : ""}${member.name}:${member.weight}`).join(",")}/${team.threshold}`;

/** What changed between two teams, for the people who are asked to approve it. */
const difference = (title: string, was: Team, to: Team): string[] => {
    const name = (member: Member) => (member.kind === "person" ? `@${member.name}` : member.name);
    return [
        ...to.members.filter((member) => !was.members.some((old) => same(old, member))).map((member) => `Add ${name(member)} to ${title}`),
        ...was.members.filter((member) => !to.members.some((next) => same(next, member))).map((member) => `Remove ${name(member)} from ${title}`),
        ...to.members.flatMap((member) => {
            const old = was.members.find((o) => same(o, member));
            return old && old.weight !== member.weight ? [`Weight of ${name(member)} in ${title}: ${old.weight} to ${member.weight}`] : [];
        }),
        ...(was.threshold !== to.threshold ? [`Approvals needed for ${title}: ${was.threshold} to ${to.threshold}`] : []),
    ];
};

/** A file of the device, as a chooser gives it to the dummy. */
export type DummyFile = { name: string; bytes: Uint8Array };

export type DummyOptions = {
    network?: string;
    /** The signed-in account; "": nobody. */
    user?: string;
    /** The program of the signed-in account (the other samples keep their own). */
    program?: ProgramState;
    /** The world; `sampleWorld()` unless given. */
    world?: Record<string, Sample>;
    /** Why a change fails, by what `did` would say of it; null: it does not. */
    fails?: (did: string) => string | null;
    requests?: Asking[];
    trusted?: TrustedApp[];
    /** False: the person cannot be asked for a file here. */
    chooser?: boolean;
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
    const now = options.now ?? (() => NOW);
    let session: Session = { ready: true, user: options.user ?? "alice", notice: "" };
    const world = options.world ?? sampleWorld();
    /** An account the world did not have is a person's, alone with its passkey. */
    const sample = (name: string): Sample =>
        (world[name] ??= {
            about: { displayName: "", bio: "", picture: "" },
            created: NOW - 30 * DAY,
            kind: "person",
            passkeyOf: name,
            manager: one(key(`${name}'s passkey`)),
            owner: one(key(`${name}'s passkey`)),
            passkeys: [{ id: "pk-1", name: "This device", added: NOW - 30 * DAY, thisDevice: true }],
            keyType: "standard",
            recovery: { ...noRecovery },
            activity: [],
            pending: [],
            program: { known: true, runs: false },
        });
    if (session.user && options.program) sample(session.user).program = options.program;
    let requests: Asking[] = [...(options.requests ?? [])];
    let trusted: TrustedApp[] = [...(options.trusted ?? [])];
    /** The files chosen so far, by handle: what `replaceProgram` reads again. */
    const files = new Map<number, DummyFile>();
    let nextHandle = 1;
    let nextRequest = 1;
    let nextChange = 2;
    let nextKey = 1;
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

    /** Why `user` may act as `account`. */
    const access = (user: string, account: string): Access => {
        const it = sample(account);
        if (user === account) return "self";
        if (it.passkeyOf === user) return "passkey";
        if (only(it.owner, user)) return only(it.manager, user) ? "owner-manager" : "owner";
        if (only(it.manager, user)) return "manager";
        return among(it.owner, user) ? "owner-team" : among(it.manager, user) ? "manager-team" : "none";
    };
    /** The weight `user` brings to the owner of `account`: the passkey's keys, or their own name's. */
    const ownerWeight = (user: string, account: string) => {
        const it = sample(account);
        const direct = it.passkeyOf === user;
        return it.owner.members.filter((member) => (member.kind === "key" ? direct : member.name === user)).reduce((sum, member) => sum + member.weight, 0);
    };
    const check = (team: Team) => {
        if (!team.members.length) throw new Error("A team needs at least one member.");
        if (team.members.some((member) => !Number.isInteger(member.weight) || member.weight < 1)) throw new Error("A weight is a whole number, 1 or more.");
        if (!Number.isInteger(team.threshold) || team.threshold < 1 || team.threshold > total(team)) throw new Error("The approvals needed are more than the team can give.");
    };
    /** A change that the owner must allow: done now, or kept until enough of the owner approve. */
    const ownerChanges = (account: string, words: string[], change: Waiting["change"]): Outcome => {
        const it = sample(account);
        const user = session.user;
        if (access(user, account) === "none") throw new Error(`You may not act as ${account}.`);
        if (ownerWeight(user, account) >= it.owner.threshold) {
            Object.assign(it, change);
            changed("authority");
            changed("profile");
            return { applied: true };
        }
        it.pending = [...it.pending, { id: `change-${nextChange++}`, words: words.join("; "), by: user, approved: among(it.owner, user) ? [user] : [], asked_at: now(), change }];
        changed("authority");
        return { applied: false };
    };
    const does = (what: string) => {
        did.push(what);
        const failure = options.fails?.(what);
        if (failure) throw new Error(failure);
    };
    const note = (account: string, what: string) => void (sample(account).activity = [{ at: now(), what }, ...sample(account).activity]);

    return {
        did,
        reads,
        session: () => session,
        onSession: (handler) => {
            handler(session);
            return listen(sessionHandlers, handler);
        },
        network: async () => options.network ?? "psinet",

        now,

        profile: async (account) => {
            reads.push(`profile ${account}`);
            const it = sample(account);
            const how = access(session.user, account);
            const accounts: Related[] = Object.keys(world)
                .filter((other) => other !== account)
                .map((other) => ({ account: other, relation: access(account, other) }))
                .filter((row): row is Related => !["self", "passkey", "none"].includes(row.relation));
            return {
                account,
                about: { ...it.about, canEdit: how !== "none" },
                created: it.created,
                createdBy: it.createdBy,
                invitedBy: it.invitedBy,
                kind: it.kind,
                access: how,
                accounts,
            };
        },
        saveAbout: async (account, about) => {
            does(`about ${account} ${JSON.stringify([about.displayName, about.bio])}`);
            if (access(session.user, account) === "none") throw new Error(`You may not act as ${account}.`);
            sample(account).about = { ...sample(account).about, ...about };
            changed("profile");
        },

        security: async (account) => {
            reads.push(`security ${account}`);
            const it = sample(account);
            if (it.passkeyOf !== session.user) return { direct: false };
            return {
                direct: true,
                passkeys: [...it.passkeys],
                canAddPasskey: true,
                keyTypes: KEY_TYPES.map((type) => ({ ...type, current: type.id === it.keyType })),
                recovery: { ...it.recovery },
                activity: [...it.activity],
            };
        },
        addPasskey: async (account) => {
            does(`add-passkey ${account}`);
            const it = sample(account);
            const name = `Passkey ${it.passkeys.length + 1}`;
            it.passkeys = [...it.passkeys, { id: `pk-${it.passkeys.length + 1}`, name, added: now(), thisDevice: false }];
            note(account, `A passkey was added: ${name}`);
            changed("security");
        },
        applyKeyType: async (account, keyType) => {
            does(`key-type ${account} ${keyType}`);
            const type = KEY_TYPES.find((one) => one.id === keyType);
            if (!type) throw new Error("The network does not provide that key type.");
            sample(account).keyType = keyType;
            note(account, `The key type was changed to ${type.name}`);
            changed("security");
        },
        setRecovery: async (account, partner, waitDays) => {
            does(`recovery ${account} ${partner || "-"} ${waitDays}`);
            if (partner && !(partner in world) && !OTHERS.includes(partner)) throw new Error(`No account is named ${partner}.`);
            if (partner === account) throw new Error("An account cannot be its own recovery partner.");
            sample(account).recovery = { partner, waitDays };
            note(account, partner ? `${partner} became the recovery partner` : "The recovery partner was removed");
            changed("security");
        },
        cancelRecovery: async (account) => {
            does(`cancel-recovery ${account}`);
            const { partner, waitDays } = sample(account).recovery;
            sample(account).recovery = { partner, waitDays };
            note(account, "The recovery was cancelled");
            changed("security");
        },

        authority: async (account): Promise<Authority> => {
            reads.push(`authority ${account}`);
            const it = sample(account);
            const user = session.user;
            return {
                manager: copy(it.manager),
                owner: copy(it.owner),
                canEdit: access(user, account) !== "none",
                pending: it.pending.map(({ id, words, by, approved, asked_at }) => ({
                    id,
                    words,
                    by,
                    approved: [...approved],
                    needed: it.owner.threshold,
                    asked_at,
                    canApprove: among(it.owner, user) && !approved.includes(user),
                })),
            };
        },
        saveAuthority: async (account, teams) => {
            does(`authority ${account} manager=${teamWords(teams.manager)} owner=${teamWords(teams.owner)}`);
            check(teams.manager);
            check(teams.owner);
            const it = sample(account);
            const words = [...difference("Day to day", it.manager, teams.manager), ...difference("Control", it.owner, teams.owner)];
            return ownerChanges(account, words, { manager: copy(teams.manager), owner: copy(teams.owner) });
        },
        handOver: async (account, which, to) => {
            does(`hand-over ${account} ${which} ${to}`);
            if (!(to in world) && !OTHERS.includes(to)) throw new Error(`No account is named ${to}.`);
            return ownerChanges(account, [which === "manager" ? `Make @${to} the manager` : `Hand over control to @${to}`], { [which]: one(person(to)) });
        },
        approve: async (account, pending) => {
            does(`approve ${account} ${pending}`);
            const it = sample(account);
            const waiting = it.pending.find((one) => one.id === pending);
            if (!waiting) throw new Error("That change is not waiting any more.");
            if (!among(it.owner, session.user)) throw new Error(`You are not one of those who control ${account}.`);
            waiting.approved = [...new Set([...waiting.approved, session.user])];
            const weight = it.owner.members.filter((member) => member.kind === "person" && waiting.approved.includes(member.name)).reduce((sum, member) => sum + member.weight, 0);
            if (weight >= it.owner.threshold) {
                Object.assign(it, waiting.change);
                it.pending = it.pending.filter((one) => one.id !== pending);
                changed("profile");
            }
            changed("authority");
        },
        accountExists: async (name) => name in world || OTHERS.includes(name),
        newKey: async () => key(`This device's key ${nextKey++}`),

        program: async (account) => {
            reads.push(`program ${account}`);
            return sample(account).program;
        },
        chooserOffered: async () => options.chooser !== false,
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
            if (access(session.user, account) === "none") throw new Error(`You are signed in as ${session.user}, who may not act as ${account}.`);
            const file = files.get(Number(chosen.handle));
            if (!file || (await sha256(file.bytes)) !== chosen.code_hash) throw new Error(PROBLEM.changed);
            const problem = problemOf(file.bytes);
            if (problem) throw new Error(problem);
            const failure = options.sendFails?.(chosen);
            if (failure) throw new Error(failure);
            sample(account).program = { known: true, runs: true, since: now() };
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
        links: options.links ?? { signIn: () => "#sign-in" },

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
