// THE DUMMY HOOKS: the contract of hooks.ts answered from memory. The mock
// (hooks-mock.ts) and the unit tests have these; no node, no plugin.
//
// It behaves as a plugin's live queries do: every open watch is handed an
// answer now and at each change; what the person does shows first as
// `pending` and then, when the network has it (`confirm`), as not; a
// refusal (`refuse`) takes it away again. Nothing here waits on a clock.
//
// NO APPROVAL IS TAKEN HERE: what waits is a notice, `review` is noted as
// asked, and an approval arrives as any change made elsewhere (`approves`).
//
// AS THE SERVICE DOES IT: whoever makes a shared account is in it at once and
// alone; the others are invited and are in it once they accept (`accepts`,
// or the person's own `invites.accept`). It needs what was asked only as far
// as those who are in it allow.
//
// A NAME'S PRICE AND WHAT THE PERSON HAS are whatever whoever makes the dummy
// gives it (`quote`, `funds`): it holds no rule of prices of its own. Nothing
// is taken from what the person has when an account is made.
import type { Amount, Draft, Group, Live, NameQuote, NameRule, Invite, Session, SharedHooks, Waiting } from "./hooks";

// (As the plugin's `name_rule()` says it, client-plugin/src/lib.rs: a name has 24 characters at the most.)
export const SAMPLE_RULE: NameRule = {
    min: 8,
    max: 24,
    allowed: "abcdefghijklmnopqrstuvwxyz0123456789-",
    firstLetter: false,
    lastHyphen: false,
    digit: false,
    reserved: ["x-", "-"],
    doubleHyphen: false,
};

export type SampleGroup = Omit<Group, "pending" | "waiting" | "invited"> & {
    invited?: string[];
    /** What it was asked to need once enough have accepted. */
    wanted?: number;
    /** Who is in it and may only look: they approve nothing and send nothing. */
    viewers?: string[];
    /** What waits in it; `approved`: who approved it (none said: whoever proposed it). */
    waiting?: (Omit<Waiting, "yours" | "ready" | "sendable"> & { approved?: string[] })[];
};

export type DummyOptions = {
    user?: string;
    rule?: NameRule;
    /** The accounts there are, the person's own included. */
    accounts?: string[];
    groups?: SampleGroup[];
    /** A refusal of the network's for everything sent; none: it is done. */
    sendFails?: () => string;
    /** False: the hooks have no `making` (as a plugin that cannot make one). */
    canMake?: boolean;
    /** False: the hooks have no `watchShared` (as a plugin with no such live query). */
    listsShared?: boolean;
    /** False: the hooks have no `switchTo`. */
    canSwitch?: boolean;
    /** True: what is sent stays pending until `confirm` or `refuse`. */
    hold?: boolean;
    /** False: the hooks have no `invites`. */
    listsInvites?: boolean;
    /** False: the hooks have no `review` (no page of the account's to open). */
    canReview?: boolean;
    /** The account's page is not opened: why, as the dock would say it. */
    reviewFails?: string;
    /** What a name costs. None: the hooks have no `making.watchQuote` (names have no price). */
    quote?: (name: string) => NameQuote;
    /** What the person has to pay for a name with. None: the hooks have no `making.watchFunds`. */
    funds?: Amount;
    /**
     * Why a name would be refused before anything is asked of the network (null: it would not). None: the hooks
     * have no `making.refusal`.
     */
    refusal?: (name: string) => string | null;
    /**
     * The way to a separate account with its own passkey: the other page's address, and what the network takes
     * there (none: the hooks have no `watchFee`). None: the hooks have no `making.separate`.
     */
    separate?: { href: string; fee?: Amount };
};

export type Dummy = SharedHooks & {
    /** Everything asked of the hooks that changes something, in order. */
    calls: string[];
    become(user: string): void;
    /** The network has what was sent first: it is as shown, no longer pending. */
    confirm(): void;
    /** The network refused what was sent first, with these words: it is gone again. */
    refuse(words: string): void;
    /** Somebody else changed an account: every watcher is answered again. */
    elsewhere(change: (groups: SampleGroup[]) => void): void;
    /** Changes made elsewhere arrive by themselves (true), or no longer do: every watcher is answered again, saying so. */
    follows(on: boolean): void;
    /** `person`, who was invited to `account`, accepts elsewhere: in it from now; every watcher is answered again. */
    accepts(account: string, person: string): void;
    /** `person` approves what waits as `id`, on the account's own page: every watcher is answered again. */
    approves(id: number, person: string): void;
    /** The person comes to have `amount`: every watcher of what they have is answered again. */
    has(amount: Amount): void;
    /** How many watches are open. */
    watching(): number;
};

type What = { kind: "create"; draft: Draft } | { kind: "accept" | "decline"; account: string };
type Sent = { owner: string; settle: (words?: string) => void } & What;

export const makeDummy = (options: DummyOptions = {}): Dummy => {
    let session: Session = { ready: true, user: options.user ?? "alice" };
    const rule = options.rule ?? SAMPLE_RULE;
    const accounts = new Set(options.accounts ?? ["alice", "bob", "carol", "dave"]);
    const groups: SampleGroup[] = (options.groups ?? []).map((group) => ({ ...group, people: [...group.people], invited: [...(group.invited ?? [])], waiting: (group.waiting ?? []).map((one) => ({ ...one })) }));
    /** Who invited whom, by account and person. */
    const invitedBy = new Map<string, string>();
    const join = (group: SampleGroup, person: string) => {
        group.invited = (group.invited ?? []).filter((one) => one !== person);
        group.people.push(person);
        group.approvers = group.people.length;
        group.needed = Math.max(1, Math.min(group.wanted ?? group.needed, group.approvers));
    };
    const inviteWatchers = new Set<(item: Live<Invite[]>) => void>();
    const unconfirmed: Sent[] = [];
    const heard = new Set<(session: Session) => void>();
    const ruleWatchers = new Set<(item: Live<NameRule>) => void>();
    const sharedWatchers = new Set<(item: Live<Group[]>) => void>();
    const quoteWatchers = new Set<(item: Live<NameQuote>) => void>();
    const fundsWatchers = new Set<(item: Live<Amount>) => void>();
    const feeWatchers = new Set<(item: Live<Amount>) => void>();
    let funds = options.funds;
    const calls: string[] = [];
    let followed = true;

    const shared = (): Live<Group[]> => {
        const me = session.user;
        const mine = unconfirmed.filter((sent) => sent.owner === me);
        return {
            pending: mine.length > 0,
            followed,
            data: [
                ...groups
                    .filter((group) => group.people.includes(me) || (group.viewers ?? []).includes(me))
                    .map((group) => ({
                        ...group,
                        pending: false,
                        people: [...group.people],
                        invited: [...(group.invited ?? [])],
                        // (As the plugin says them. Whose turn it is to approve: whoever approves and has not. Ready: it
                        // has the approvals it needs. To send: ready, for whoever approves; who may only look sends nothing.)
                        waiting: (group.waiting ?? []).map(({ approved, ...one }) => {
                            const approves = group.people.includes(me);
                            const ready = one.approvals >= one.needed;
                            return { ...one, yours: approves && !(approved ?? [one.proposer]).includes(me), ready, sendable: ready && approves };
                        }),
                    })),
                ...mine.flatMap((sent) => (sent.kind === "create" ? [{ account: sent.draft.name, pending: true, people: [me], invited: sent.draft.people.filter((one) => one !== me), needed: 1, approvers: 1, waiting: [] }] : [])),
            ],
        };
    };
    /** What the person is invited to: every account that names them among its invited. */
    const invited = (): Live<Invite[]> => {
        const me = session.user;
        const mine = unconfirmed.filter((sent) => sent.owner === me);
        const answer = (account: string) => mine.find((sent) => (sent.kind === "accept" || sent.kind === "decline") && sent.account === account)?.kind;
        return {
            pending: mine.some((sent) => sent.kind === "accept" || sent.kind === "decline"),
            followed,
            data: groups
                .filter((group) => (group.invited ?? []).includes(me))
                .map((group) => ({
                    account: group.account,
                    by: invitedBy.get(`${group.account} ${me}`) ?? group.people[0] ?? "",
                    people: [...group.people],
                    needed: group.needed,
                    approvers: group.approvers,
                    pending: answer(group.account) === "accept" ? "accepting" : answer(group.account) === "decline" ? "declining" : "",
                })),
        };
    };
    const tell = () => {
        if (!session.user) return;
        for (const watcher of [...sharedWatchers]) watcher(shared());
        for (const watcher of [...inviteWatchers]) watcher(invited());
    };
    const become = (user: string) => {
        session = { ready: true, user };
        heard.forEach((handler) => handler(session));
        if (user) for (const watcher of [...ruleWatchers]) watcher({ pending: false, followed: true, data: rule });
        tell();
    };
    /** Why the network would refuse it; none: it takes it. */
    const refusal = (sent: Sent): string | undefined => {
        const refused = options.sendFails?.();
        if (refused) return refused;
        if (sent.kind === "accept" || sent.kind === "decline") return groups.some((group) => group.account === sent.account && (group.invited ?? []).includes(sent.owner)) ? undefined : "There is no such invitation.";
        if (sent.kind !== "create") return undefined;
        // (As the plugin answers it on a node: the chain's refusal, with its kind before the words.)
        if (accounts.has(sent.draft.name)) return `chain: The name ${sent.draft.name} is already taken. Choose another.`;
        const nobody = sent.draft.people.find((person) => !accounts.has(person));
        return nobody ? `There is no account ${nobody}.` : undefined;
    };
    const settle = (words?: string) => {
        const sent = unconfirmed.shift();
        if (!sent) return;
        if (!words && sent.kind === "create") {
            accounts.add(sent.draft.name);
            const invited = sent.draft.people.filter((one) => one !== sent.owner);
            for (const person of invited) invitedBy.set(`${sent.draft.name} ${person}`, sent.owner);
            groups.push({ account: sent.draft.name, people: [sent.owner], invited, needed: 1, approvers: 1, wanted: sent.draft.needed, waiting: [] });
        }
        if (!words && (sent.kind === "accept" || sent.kind === "decline")) {
            const group = groups.find((one) => one.account === sent.account);
            if (group && sent.kind === "accept") join(group, sent.owner);
            else if (group) group.invited = (group.invited ?? []).filter((one) => one !== sent.owner);
        }
        tell();
        sent.settle(words);
    };
    const send = (what: What) =>
        new Promise<void>((resolve, reject) => {
            if (!session.user) return reject(new Error("Sign in first."));
            const sent: Sent = { ...what, owner: session.user, settle: (words) => (words ? reject(new Error(words)) : resolve()) };
            unconfirmed.push(sent);
            tell();
            if (!options.hold) settle(refusal(sent));
        });
    return {
        calls,
        become,
        confirm: () => settle(),
        refuse: (words) => settle(words),
        elsewhere: (change) => {
            change(groups);
            tell();
        },
        follows: (on) => {
            followed = on;
            tell();
        },
        accepts: (account, person) => {
            const group = groups.find((one) => one.account === account);
            if (!group || !(group.invited ?? []).includes(person)) throw new Error(`${person} is not invited to ${account}`);
            join(group, person);
            tell();
        },
        approves: (id, person) => {
            const one = groups.flatMap((group) => group.waiting ?? []).find((waiting) => waiting.id === id);
            if (!one) throw new Error(`nothing waits as ${id}`);
            one.approved = [...(one.approved ?? [one.proposer]), person];
            one.approvals += 1;
            tell();
        },
        has: (amount) => {
            funds = amount;
            for (const watcher of [...fundsWatchers]) watcher({ pending: false, followed: true, data: funds });
        },
        watching: () => ruleWatchers.size + sharedWatchers.size + inviteWatchers.size + quoteWatchers.size + fundsWatchers.size + feeWatchers.size,
        session: () => session,
        onSession: (handler) => {
            heard.add(handler);
            return () => void heard.delete(handler);
        },
        signIn: () => void calls.push("sign-in"),
        ...(options.canMake === false
            ? {}
            : {
                  making: {
                      watchRule: (onItem: (item: Live<NameRule>) => void) => {
                          ruleWatchers.add(onItem);
                          if (session.user) onItem({ pending: false, followed: true, data: rule });
                          return () => void ruleWatchers.delete(onItem);
                      },
                      // (Answered at once, as a plugin that holds the rule answers it: the figure is there at each key.)
                      ...(options.quote
                          ? {
                                watchQuote: (name: string, onItem: (item: Live<NameQuote>) => void) => {
                                    quoteWatchers.add(onItem);
                                    onItem({ pending: false, followed: true, data: options.quote!(name) });
                                    return () => void quoteWatchers.delete(onItem);
                                },
                            }
                          : {}),
                      ...(options.funds
                          ? {
                                watchFunds: (onItem: (item: Live<Amount>) => void) => {
                                    fundsWatchers.add(onItem);
                                    onItem({ pending: false, followed: true, data: funds });
                                    return () => void fundsWatchers.delete(onItem);
                                },
                            }
                          : {}),
                      // (Answered a moment later, as a plugin answers a call.)
                      ...(options.refusal ? { refusal: async (name: string) => options.refusal!(name) } : {}),
                      create: (draft: Draft) => {
                          calls.push(`create ${draft.name} [${draft.people.join(" ")}] ${draft.needed}`);
                          return send({ kind: "create", draft: { ...draft, people: [...draft.people] } });
                      },
                      ...(options.separate
                          ? {
                                separate: {
                                    href: options.separate.href,
                                    ...(options.separate.fee
                                        ? {
                                              watchFee: (onItem: (item: Live<Amount>) => void) => {
                                                  feeWatchers.add(onItem);
                                                  onItem({ pending: false, followed: true, data: options.separate!.fee! });
                                                  return () => void feeWatchers.delete(onItem);
                                              },
                                          }
                                        : {}),
                                },
                            }
                          : {}),
                  },
              }),
        ...(options.canSwitch === false
            ? {}
            : {
                  switchTo: async (account: string) => {
                      calls.push(`switch ${account}`);
                      become(account);
                  },
              }),
        ...(options.listsShared === false
            ? {}
            : {
                  watchShared: (onItem: (item: Live<Group[]>) => void) => {
                      sharedWatchers.add(onItem);
                      if (session.user) onItem(shared());
                      return () => void sharedWatchers.delete(onItem);
                  },
              }),
        ...(options.listsInvites === false
            ? {}
            : {
                  invites: {
                      watch: (onItem: (item: Live<Invite[]>) => void) => {
                          inviteWatchers.add(onItem);
                          if (session.user) onItem(invited());
                          return () => void inviteWatchers.delete(onItem);
                      },
                      accept: (account: string) => {
                          calls.push(`accept ${account}`);
                          return send({ kind: "accept", account });
                      },
                      decline: (account: string) => {
                          calls.push(`decline ${account}`);
                          return send({ kind: "decline", account });
                      },
                  },
              }),
        ...(options.canReview === false
            ? {}
            : {
                  review: async (account: string, id: number) => {
                      calls.push(`review ${account} ${id}`);
                      if (options.reviewFails) throw new Error(options.reviewFails);
                  },
              }),
    };
};
