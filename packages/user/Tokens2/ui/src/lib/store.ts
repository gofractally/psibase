// The wallet as this page shows it, kept by the wallet's client plugin.
//
// The store SUBSCRIBES FIRST and then reads: the plugin's events are not
// replayed, and both come through the one ordered channel, so nothing is
// missed between a read's answer and the events after it. An event says
// that something changed; the store then reads again what it shows (the
// plugin answers from its own tables: no request goes to the node for
// it). One read at a time; a change that comes during a read is read
// once more after it. Nothing is polled, there is no timer, and the tab
// is never reloaded: another account or a new start of the plugin
// (`onSession`) voids what was read, and it is read again.
import type {
    Balance,
    Held,
    PendingTransfer,
    TokenInfo,
    Wallet,
} from "./schemas";

import {
    type AccountRow,
    type BalanceLine,
    type Home,
    type Liveness,
    type PluginHeld,
    type PluginToken,
    type WaitingRow,
    type WalletPlugin,
    all,
} from "./plugin";

/** A token's details as the legacy forms name them. */
export const tokenInfo = (token: PluginToken): TokenInfo => ({
    id: token.id,
    precision: token.precision,
    symbol: token.symbol,
    unrecallable: token.unrecallable,
    issued: token.issued,
    burned: token.burned,
    maxIssued: token.max_issued,
    iconHash: token.icon_hash,
});

/**
 * What the write forms still check for themselves until they are the
 * plugin's forms (slice 2): the raw rows, in the shape those forms were
 * written for. Nothing that is DRAWN as the wallet comes from here.
 */
const forForms = (
    user: string,
    accounts: AccountRow[],
    waiting: WaitingRow[],
    balances: BalanceLine[],
    held: PluginHeld[],
): Wallet => {
    const tokens = new Map<number, TokenInfo>();
    for (const row of accounts) tokens.set(row.token.id, tokenInfo(row.token));
    for (const line of balances)
        tokens.set(line.token.id, tokenInfo(line.token));
    return {
        user,
        tokens: [...tokens.values()],
        balances: balances.map(
            (line): Balance => ({
                tokenId: line.token.id,
                amount: line.amount,
                heldForMe: line.held_for_me,
                heldForOthers: line.held_for_others,
                state:
                    line.state === "accept" || line.state === "reject"
                        ? line.state
                        : "ask",
            }),
        ),
        pending: waiting.map(
            ({ transfer }): PendingTransfer => ({
                tokenId: transfer.token_id,
                creditor: transfer.creditor,
                debitor: transfer.debitor,
                amount: transfer.amount,
                memo: transfer.memo,
                tag: transfer.tag,
            }),
        ),
        heldForMe: held.map(
            (h): Held => ({
                custodian: h.custodian,
                account: user,
                tokenId: h.token_id,
                amount: h.amount,
                kind: h.kind,
                tag: h.tag,
                withdrawable: h.withdrawable,
                wholeOnly: h.whole_only,
            }),
        ),
    };
};

/** What the signed-in user's screens draw. */
export type WalletView = {
    user: string;
    /** The user's accounts of every token, as the plugin lists them. */
    accounts: AccountRow[];
    /** The transfers that wait, either way. */
    waiting: WaitingRow[];
    /** For the legacy write forms' own checks only (see `forForms`). */
    forms: Wallet;
};

export type StoreState = {
    /** The head of the first screen; `null` until it was first answered. */
    home: Home | null;
    /** Whether the wallet is kept current, in the plugin's words. */
    liveness: Liveness | null;
    /** `null`: nobody is signed in, or the wallet has not been read yet. */
    view: WalletView | null;
};

const EMPTY: StoreState = { home: null, liveness: null, view: null };

type Listener = () => void;

export class WalletStore {
    private state: StoreState = EMPTY;
    private readonly listeners = new Set<Listener>();
    private readonly historyListeners = new Set<Listener>();
    private readonly ownedListeners = new Set<Listener>();
    private started = false;
    private reading = false;
    private again = false;
    /** Counts the sessions: an answer asked for in an older one is void. */
    private epoch = 0;
    /** Counts what `liveness_changed` said: it is newer than a read begun before it. */
    private said = 0;
    /** Those who asked again (`asked`) and wait for the answer. */
    private waiters: Listener[] = [];

    constructor(
        private readonly plugin: WalletPlugin,
        /** Told of every token's details as they are read. */
        private readonly noteTokens: (tokens: TokenInfo[]) => void = () => {},
    ) {}

    getState = (): StoreState => this.state;

    /**
     * Whose wallet the plugin answers for NOW, as far as the store was
     * told: `undefined` from the moment a session ends until the new
     * one's first answer, and before the first answer of all. What is
     * read for an account is kept only while this is that account
     * (`./account-reads.ts`).
     */
    user = (): string | undefined => this.state.home?.user;

    subscribe = (listener: Listener): (() => void) => {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    };

    /** Told when the user's history has new entries. Never told that a session ended. */
    onHistory = (listener: Listener): (() => void) => {
        this.historyListeners.add(listener);
        return () => this.historyListeners.delete(listener);
    };

    /** Told when the tokens the user owns changed. Never told that a session ended. */
    onOwned = (listener: Listener): (() => void) => {
        this.ownedListeners.add(listener);
        return () => this.ownedListeners.delete(listener);
    };

    /**
     * Asks the plugin again, and resolves once a read begun AFTER this
     * call has been answered (or has failed) for the session that is
     * current then: an answer asked for in a session that ended since is
     * not it, and the new session's first answer is waited for. Until it
     * resolves, whose wallet the plugin answers for is still being asked.
     */
    asked(): Promise<void> {
        const answered = new Promise<void>((resolve) =>
            this.waiters.push(resolve),
        );
        void this.read();
        return answered;
    }

    /** Subscribes, then reads. Once: later calls do nothing. */
    start(): void {
        if (this.started) return;
        this.started = true;
        const { plugin } = this;
        const changed = () => void this.read();
        plugin.on("synced", changed);
        plugin.on("answered", changed);
        plugin.on("stale", changed);
        plugin.on("balance_changed", changed);
        plugin.on("escrow_changed", changed);
        plugin.on("token_changed", changed);
        plugin.on("liveness_changed", ({ liveness }) => this.live(liveness));
        plugin.on("history_changed", () => tell(this.historyListeners));
        plugin.on("owned_changed", () => tell(this.ownedListeners));
        plugin.onSession(() => {
            // Another account, or a new start of the plugin: everything
            // read is void, and what is being read is not waited for.
            this.epoch++;
            this.reading = false;
            // The history and owned listeners are NOT told: each of
            // their lists is kept under its account's name, the pages of
            // the account that was are still on screen for a moment, and
            // a read made for them now would be answered for the new
            // account. The new account's lists are read by themselves.
            this.set(EMPTY);
            void this.read();
        });
        void this.read();
    }

    private set(state: StoreState): void {
        this.state = state;
        tell(this.listeners);
    }

    private live(liveness: Liveness): void {
        this.said++;
        const { home } = this.state;
        this.set({
            ...this.state,
            liveness,
            home: home ? { ...home, liveness } : home,
        });
    }

    /** Reads what is shown; a call during a read has it read once more. */
    private async read(): Promise<void> {
        if (this.reading) {
            this.again = true;
            return;
        }
        this.reading = true;
        const epoch = this.epoch;
        do {
            this.again = false;
            try {
                const said = this.said;
                const state = await this.readOnce();
                if (epoch !== this.epoch) return;
                const { liveness } = this.state;
                this.set(
                    said === this.said || !liveness || !state.home
                        ? state
                        : {
                              ...state,
                              liveness,
                              home: { ...state.home, liveness },
                          },
                );
            } catch (error) {
                if (epoch !== this.epoch) return;
                // What is shown stays; the pill says how things stand, and
                // the plugin says (`synced`) when it can be read again.
                console.warn("The wallet could not be read:", error);
            }
        } while (this.again);
        this.reading = false;
        // Every read asked for before now has been answered, in the
        // session that is current.
        const waiters = this.waiters;
        this.waiters = [];
        tell(new Set(waiters));
    }

    private async readOnce(): Promise<StoreState> {
        const { plugin } = this;
        const home = await plugin.call("home", {});
        if (!home.user) return { home, liveness: home.liveness, view: null };
        // Every list is read as far as the plugin's tables hold it: they
        // start from the first hundred rows of each of the node's lists
        // and GROW with what happens after (core/src/view.rs: `PAGE`,
        // `Reach`), so no list ends at a hundred. The forms' checks see
        // every balance the list of accounts shows.
        const [accounts, rows, balances, held] = await Promise.all([
            all((page) => plugin.call("accounts", { token: 0, page })),
            all((page) =>
                plugin.call("waiting_rows", { page, from_now_on: false }),
            ),
            all((page) => plugin.call("balances", { page })),
            all((page) => plugin.call("held_for_me", { page })),
        ]);
        const forms = forForms(home.user, accounts, rows, balances, held);
        this.noteTokens(forms.tokens);
        return {
            home,
            liveness: home.liveness,
            view: { user: home.user, accounts, waiting: rows, forms },
        };
    }
}

const tell = (listeners: Set<Listener>) => {
    for (const listener of [...listeners]) listener();
};
