// WHAT THE PAGE COUNTS FOR THE PERSON TO SEE: the proofs and shares the chain took that were sent from this
// device, the points of the reels' own game, the tries a second the device last made, and whether the
// person wants the machine silent. They are for show and worth nothing; nothing that is paid depends on them.
//
// The plugin keeps them for the account, in the host's storage for the device (its `count` and `mute`),
// never in the page's own storage: a page loaded again goes on from them. With nobody signed in they are
// counted while the page stays open and no longer.

/** The counts, in the page's own numbers (shares and points in their units of a ten-thousandth). */
export type Counts = { proofs: number; shares: number; points: number; rate: number; muted: boolean };

export const NOTHING: Counts = { proofs: 0, shares: 0, points: 0, rate: 0, muted: false };

/** What the plugin says it keeps: a large number as its digits. */
export type Said = { proofs: number; shares: number | string; points: number | string; rate: number; muted: boolean };

/** The plugin's `count` and `mute`, as this needs them: each answers what is kept now. */
export type Keeper = {
    count: (add: { proofs: number; shares: number; points: number; rate: number }) => Promise<Said>;
    mute: (muted: boolean) => Promise<Said>;
};

const figure = (value: unknown): number => {
    const n = typeof value === "string" ? Number(value) : value;
    return typeof n === "number" && Number.isFinite(n) && n >= 0 ? n : 0;
};

/**
 * ONE ACCOUNT'S COUNTS AS THE PAGE SHOWS THEM: what the plugin last said it keeps, and on top of it what
 * was added here that no answer has yet. Each addition shows at once; the calls go one after another, so
 * an answer is never older than the one before it. What the plugin could not keep (no plugin, or it
 * refused) stays counted here while the page is open.
 */
export class Counter {
    private kept = NOTHING;
    private owed = { proofs: 0, shares: 0, points: 0, rate: 0 };
    /** What the person last chose in this page; undefined: no choice made here, what is kept stands. */
    private chosen?: boolean;
    private last: Promise<void> = Promise.resolve();

    /** `keeper`: null where nobody is signed in. `tell`: called with the counts when an answer changed them. */
    constructor(
        private readonly keeper: Keeper | null,
        private readonly tell: (now: Counts) => void,
    ) {}

    now(): Counts {
        const { kept, owed } = this;
        return {
            proofs: kept.proofs + owed.proofs,
            shares: kept.shares + owed.shares,
            points: kept.points + owed.points,
            rate: owed.rate || kept.rate,
            muted: this.chosen ?? kept.muted,
        };
    }

    private after(call: () => Promise<Said>, answered: () => void) {
        this.last = this.last
            .then(call)
            .then((said) => {
                this.kept = { proofs: figure(said.proofs), shares: figure(said.shares), points: figure(said.points), rate: figure(said.rate), muted: said.muted === true };
                answered();
                this.tell(this.now());
            })
            .catch(() => undefined);
    }

    /** Adds to the counts (a rate other than 0 takes the last one's place) and says what they are now. */
    add(more: Partial<Omit<Counts, "muted">> = {}): Counts {
        const add = { proofs: Math.round(figure(more.proofs)), shares: Math.round(figure(more.shares)), points: Math.round(figure(more.points)), rate: Math.round(figure(more.rate)) };
        const { owed, keeper } = this;
        owed.proofs += add.proofs;
        owed.shares += add.shares;
        owed.points += add.points;
        if (add.rate) owed.rate = add.rate;
        // (Nothing to add: nothing is asked.)
        if (keeper && (add.proofs || add.shares || add.points || add.rate))
            this.after(
                () => keeper.count(add),
                () => {
                    owed.proofs -= add.proofs;
                    owed.shares -= add.shares;
                    owed.points -= add.points;
                    if (owed.rate === add.rate) owed.rate = 0;
                },
            );
        return this.now();
    }

    /** Asks what is kept: `tell` hears it. Says the counts as they are known now. */
    read(): Counts {
        const { keeper } = this;
        if (keeper) this.after(() => keeper.count({ proofs: 0, shares: 0, points: 0, rate: 0 }), () => undefined);
        return this.now();
    }

    /** The person's choice of a silent machine, kept from now on; says the counts as they are now. */
    mute(muted: boolean): Counts {
        const { keeper } = this;
        this.chosen = muted;
        // (An answer never takes a choice made here back: the last one made is what holds.)
        if (keeper) this.after(() => keeper.mute(muted), () => undefined);
        return this.now();
    }
}
