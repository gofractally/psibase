// THE DUMMY HOOKS: the contract of hooks.ts answered from memory. No node, no plugin. The unit tests (page.test.ts)
// are the page with these.
//
// It behaves as the plugin's live query does: every open watch is handed an answer now and at each change; what the
// person does shows first as `pending` and then, when `confirm` is called (the network has it), as not; a refusal
// (`refuse`) takes the pending change away again. Two pages mounted on one dummy are two pages of one account.
import type { Live, Mine, NftHooks, Session } from "./hooks";

export type DummyOptions = {
    user?: string;
    mine?: Partial<Mine>;
    /** Sending is refused at once, with these words (nothing shows as pending). */
    sendFails?: () => string | undefined;
};

type Change = {
    /** What shows while the network has not confirmed it. */
    shown: (mine: Mine) => Mine;
    /** What the network makes of it. */
    applied: (mine: Mine) => Mine;
    settle: (refused?: string) => void;
};

const byId = <T extends { id: number }>(rows: T[]) => [...rows].sort((a, b) => a.id - b.id);

export const makeDummy = (options: DummyOptions = {}) => {
    let session: Session = { ready: true, user: options.user ?? "alice", notice: "" };
    const blank = (): Mine => ({ account: session.user, owned: [], incoming: [], autoAccept: [], more: false });
    let confirmed: Mine = { ...blank(), ...options.mine };
    let unconfirmed: Change[] = [];
    let followed = true;
    /** The id the network gives the next new NFT. */
    let nextId = 100;

    const sessionHandlers = new Set<(session: Session) => void>();
    const watchers = new Set<(item: Live<Mine>) => void>();
    /** What was asked of the hooks, in order: `give [3,"carol","for you"]`, `burn [3]`, ... */
    const calls: string[] = [];

    /** While set, nothing watched can be read: every answer is this error (`unreadable`, `readable`). */
    let broken: string | undefined;
    const mine = (): Live<Mine> => ({ pending: unconfirmed.length > 0, followed, data: unconfirmed.reduce((now, change) => change.shown(now), confirmed) });
    const answer = (): Live<Mine> => (broken === undefined ? mine() : { pending: false, followed, error: broken });
    const tell = () => {
        if (session.user) for (const watcher of [...watchers]) watcher(answer());
    };

    /** The network has what was sent: it is as the network made it, no longer pending. */
    const confirm = () => {
        const settled = unconfirmed;
        confirmed = settled.reduce((now, change) => change.applied(now), confirmed);
        unconfirmed = [];
        tell();
        for (const change of settled) change.settle();
    };
    /** The network refused what was sent: it is as it was. */
    const refuse = (words: string) => {
        const settled = unconfirmed;
        unconfirmed = [];
        tell();
        for (const change of settled) change.settle(words);
    };
    const send = (name: string, args: unknown[], shown: (mine: Mine) => Mine, applied = shown) =>
        new Promise<void>((resolve, reject) => {
            calls.push(`${name} ${JSON.stringify(args)}`);
            const refused = options.sendFails?.();
            if (refused) return reject(new Error(refused));
            unconfirmed.push({ shown, applied, settle: (words) => (words ? reject(new Error(words)) : resolve()) });
            tell();
        });

    const hooks: NftHooks = {
        session: () => session,
        onSession: (handler) => {
            sessionHandlers.add(handler);
            return () => void sessionHandlers.delete(handler);
        },
        watchMine: (onItem) => {
            watchers.add(onItem);
            if (session.user) onItem(answer());
            return () => void watchers.delete(onItem);
        },
        retry: () => {
            calls.push("retry");
            tell();
        },
        // (A new NFT's id is the network's to give: it shows when the network has it.)
        mint: () => send("mint", [], (now) => now, (now) => ({ ...now, owned: byId([...now.owned, { id: nextId++, issuer: now.account, offeredTo: "" }]) })),
        give: (id, to, memo) => send("give", [id, to, memo], (now) => ({ ...now, owned: now.owned.map((nft) => (nft.id === id ? { ...nft, offeredTo: to } : nft)) })),
        take: (id, memo) =>
            send("take", [id, memo], (now) => {
                const offer = now.incoming.find((nft) => nft.id === id);
                return offer ? { ...now, incoming: now.incoming.filter((nft) => nft.id !== id), owned: byId([...now.owned, { id, issuer: offer.issuer, offeredTo: "" }]) } : now;
            }),
        takeBack: (id, memo) => send("takeBack", [id, memo], (now) => ({ ...now, owned: now.owned.map((nft) => (nft.id === id ? { ...nft, offeredTo: "" } : nft)) })),
        burn: (id) => send("burn", [id], (now) => ({ ...now, owned: now.owned.filter((nft) => nft.id !== id) })),
        setAutoAccept: (issuer, on) => send("setAutoAccept", [issuer, on], (now) => ({ ...now, autoAccept: [...now.autoAccept.filter((name) => name !== issuer), ...(on ? [issuer] : [])] })),
    };

    return {
        hooks,
        calls,
        confirm,
        refuse,
        /** How many watches are open. */
        watching: () => watchers.size,
        /** Something changed elsewhere (another account acted, or this one on another device): it is as the network has it. */
        changedElsewhere: (change: (now: Mine) => Mine) => {
            confirmed = change(confirmed);
            tell();
        },
        /** Nothing watched can be read from now on (the plugin could not be started): every watcher is told so. */
        unreadable: (error: string) => {
            broken = error;
            tell();
        },
        /** It can be read again; nobody is told until they ask again (`retry`). */
        readable: () => void (broken = undefined),
        /** Whether changes made elsewhere arrive by themselves from now on; every watcher is answered again. */
        follow: (now: boolean) => {
            followed = now;
            tell();
        },
        /** Another account, or nobody (""). What was shown is void. */
        signIn: (user: string, theirs: Partial<Mine> = {}) => {
            session = { ready: true, user, notice: "" };
            confirmed = { ...blank(), ...theirs };
            unconfirmed = [];
            sessionHandlers.forEach((handler) => handler(session));
            tell();
        },
        /** The plugin is started again for the same account: for a moment it is not known who is signed in, then all is answered anew. */
        startedAgain: () => {
            const was = session;
            session = { ready: false, user: "", notice: "" };
            sessionHandlers.forEach((handler) => handler(session));
            session = was;
            sessionHandlers.forEach((handler) => handler(session));
            tell();
        },
        notice: (notice: string) => {
            session = { ...session, notice };
            sessionHandlers.forEach((handler) => handler(session));
        },
    };
};

export type Dummy = ReturnType<typeof makeDummy>;
