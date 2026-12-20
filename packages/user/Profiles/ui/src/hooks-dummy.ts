// THE DUMMY HOOKS: the contract of hooks.ts answered from memory. No node, no plugin. The mock (hooks-mock.ts) and
// the unit tests (page.test.ts) are the page with these.
//
// It behaves as the plugin's live queries do: every open watch is handed an answer now and at each change; what the
// person does shows first as `pending` and then, when `confirm` is called (the network has it), as not; a refusal
// (`refuse`) takes the pending change away again. Two pages mounted on one dummy are two pages of one account.
import type { Asking, Decisions, Granted, Live, Mine, PictureBytes, ProfilesHooks, Session } from "./hooks";
import { pictureAddress } from "./picture-address";

export const NOW = 1_781_000_000;
export const THIS_NODE = "https://psibase.example";

export type DummyOptions = {
    user?: string;
    mine?: Partial<Mine>;
    decisions?: Partial<Decisions>;
    /** The picture the person chooses when asked; a rejection: the file was no picture. */
    pick?: () => Promise<PictureBytes | null>;
    /** How a change the network has not confirmed is settled by itself: after so many milliseconds. None: by `confirm` or `refuse`. */
    settleAfterMs?: number;
    /** Sending is refused at once, with these words (nothing shows as pending). */
    sendFails?: () => string | undefined;
};

type Change = { apply: (mine: Mine) => Mine; settle: (refused?: string) => void };

export const makeDummy = (options: DummyOptions = {}) => {
    let session: Session = { ready: true, user: options.user ?? "alice", notice: "" };
    const blank = (): Mine => ({ account: session.user, displayName: "", bio: "", picture: "", pictureBlock: 0, unsavedPicture: null, provider: "" });
    let confirmed: Mine = { ...blank(), ...options.mine };
    let decisions: Decisions = { permissions: [], declined: [], requests: [], ...options.decisions };
    let unconfirmed: Change[] = [];
    let followed = true;
    let block = 100;
    let asked = 0;

    const sessionHandlers = new Set<(session: Session) => void>();
    const mineWatchers = new Set<(item: Live<Mine>) => void>();
    const decisionWatchers = new Set<(item: Live<Decisions>) => void>();
    const presentHandlers = new Set<(request: string) => void>();
    /** What was asked of the hooks, in order: `save {...}`, `setPicture 3`, ... */
    const calls: string[] = [];

    /** While set, nothing watched can be read: every answer is this error (`unreadable`, `readable`). */
    let broken: string | undefined;
    const mineAnswer = (): Live<Mine> => (broken === undefined ? mine() : { pending: false, followed, error: broken });
    const decisionsAnswer = (): Live<Decisions> => (broken === undefined ? { pending: false, followed, data: decisions } : { pending: false, followed, error: broken });
    const mine = (): Live<Mine> => ({ pending: unconfirmed.length > 0, followed, data: unconfirmed.reduce((now, change) => change.apply(now), confirmed) });
    const tellMine = () => {
        if (session.user) for (const watcher of [...mineWatchers]) watcher(mineAnswer());
    };
    const tellDecisions = () => {
        if (session.user) for (const watcher of [...decisionWatchers]) watcher(decisionsAnswer());
    };

    /** The network has what was sent: it is as shown, no longer pending. */
    const confirm = () => {
        const settled = unconfirmed;
        confirmed = mine().data!;
        // (A picture the network has is shown from its address.)
        if (confirmed.unsavedPicture) confirmed = { ...confirmed, unsavedPicture: null, picture: `/avatar/${confirmed.account}`, pictureBlock: ++block };
        unconfirmed = [];
        tellMine();
        for (const change of settled) change.settle();
    };
    /** The network refused what was sent: it is as it was. */
    const refuse = (words: string) => {
        const settled = unconfirmed;
        unconfirmed = [];
        tellMine();
        for (const change of settled) change.settle(words);
    };
    const send = (apply: (mine: Mine) => Mine) =>
        new Promise<void>((resolve, reject) => {
            const refused = options.sendFails?.();
            if (refused) return reject(new Error(refused));
            unconfirmed.push({ apply, settle: (words) => (words ? reject(new Error(words)) : resolve()) });
            tellMine();
            if (options.settleAfterMs !== undefined) setTimeout(confirm, options.settleAfterMs);
        });
    const decided = async (change: (now: Decisions) => Decisions) => {
        decisions = change(decisions);
        tellDecisions();
    };
    const without = (list: Granted[], app: string) => list.filter((row) => row.app !== app);

    const hooks: ProfilesHooks = {
        session: () => session,
        onSession: (handler) => {
            sessionHandlers.add(handler);
            return () => void sessionHandlers.delete(handler);
        },
        watchMine: (onItem) => {
            mineWatchers.add(onItem);
            if (session.user) onItem(mineAnswer());
            return () => void mineWatchers.delete(onItem);
        },
        watchDecisions: (onItem) => {
            decisionWatchers.add(onItem);
            if (session.user) onItem(decisionsAnswer());
            return () => void decisionWatchers.delete(onItem);
        },
        retry: () => {
            calls.push("retry");
            tellMine();
            tellDecisions();
        },
        save: (change) => {
            calls.push(`save ${JSON.stringify(change)}`);
            return send((now) => ({ ...now, ...(change.words ?? {}), ...(change.provider === null ? {} : { provider: change.provider }) }));
        },
        choosePicture: () => (options.pick ? options.pick() : Promise.resolve(null)),
        setPicture: (picture) => {
            calls.push(`setPicture ${picture.contentType} ${picture.image.length}`);
            return send((now) => ({ ...now, unsavedPicture: picture }));
        },
        removePicture: () => {
            calls.push("removePicture");
            return send((now) => ({ ...now, picture: "", unsavedPicture: null }));
        },
        grant: (app) => {
            calls.push(`grant ${app}`);
            return decided((now) => ({ ...now, declined: without(now.declined, app), permissions: [...without(now.permissions, app), { app, since: NOW }] }));
        },
        revoke: (app) => {
            calls.push(`revoke ${app}`);
            return decided((now) => ({ ...now, permissions: without(now.permissions, app) }));
        },
        askAgain: (app) => {
            calls.push(`askAgain ${app}`);
            return decided((now) => ({ ...now, declined: without(now.declined, app) }));
        },
        answerRequest: (id, allow) => {
            calls.push(`answerRequest ${id} ${allow}`);
            return decided((now) => {
                const request = now.requests.find((r) => r.id === id);
                if (!request) return now;
                const row = { app: request.app, since: NOW };
                return {
                    requests: now.requests.filter((r) => r.id !== id),
                    permissions: allow ? [...without(now.permissions, request.app), row] : now.permissions,
                    declined: allow ? now.declined : [...without(now.declined, request.app), row],
                };
            });
        },
        onPresent: (handler) => {
            presentHandlers.add(handler);
            return () => void presentHandlers.delete(handler);
        },
        pictureSrc: pictureAddress,
        thisNode: () => THIS_NODE,
        links: { home: () => "https://psibase.example/" },
    };

    return {
        hooks,
        calls,
        confirm,
        refuse,
        /** How many watches are open. */
        watching: () => mineWatchers.size + decisionWatchers.size,
        /** An app asks to read profiles, with its reason. */
        appAsks: (app: string, why = "", origin = app): Asking => {
            const request = { id: `r${++asked}`, app, origin, account: session.user, why, askedAt: NOW };
            decisions = { ...decisions, requests: [...decisions.requests, request] };
            tellDecisions();
            return request;
        },
        /** The plugin asks for this page, to decide `request`. */
        present: (request: string) => presentHandlers.forEach((handler) => handler(request)),
        /** The profile changed elsewhere (another device): it is as the network has it. */
        changedElsewhere: (change: Partial<Mine>) => {
            confirmed = { ...confirmed, ...change };
            tellMine();
        },
        /** Nothing watched can be read from now on (the plugin could not be started): every watcher is told so. */
        unreadable: (error: string) => {
            broken = error;
            tellMine();
            tellDecisions();
        },
        /** It can be read again; nobody is told until they ask again (`retry`). */
        readable: () => void (broken = undefined),
        /** The watched answer cannot be read. */
        failMine: (error: string) => mineWatchers.forEach((watcher) => watcher({ pending: false, followed, error })),
        /** Whether changes made elsewhere arrive by themselves from now on; every watcher is answered again. */
        follow: (now: boolean) => {
            followed = now;
            tellMine();
            tellDecisions();
        },
        /** Another account, or nobody (""). What was shown is void. */
        signIn: (user: string, theirs: Partial<Mine> = {}) => {
            session = { ready: true, user, notice: "" };
            confirmed = { ...blank(), ...theirs };
            unconfirmed = [];
            decisions = { permissions: [], declined: [], requests: [] };
            sessionHandlers.forEach((handler) => handler(session));
            tellMine();
            tellDecisions();
        },
        /** The plugin is started again for the same account: for a moment it is not known who is signed in, then all is answered anew. */
        startedAgain: () => {
            const was = session;
            session = { ready: false, user: "", notice: "" };
            sessionHandlers.forEach((handler) => handler(session));
            session = was;
            sessionHandlers.forEach((handler) => handler(session));
            tellMine();
            tellDecisions();
        },
        notice: (notice: string) => {
            session = { ...session, notice };
            sessionHandlers.forEach((handler) => handler(session));
        },
    };
};

export type Dummy = ReturnType<typeof makeDummy>;
