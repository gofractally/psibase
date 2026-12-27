// HOME · ONE SHEET OF THE DOCK'S OWN AT A TIME, IN THE ORDER THEIR QUESTIONS CAME (no element is touched here).
//
// The dock has more than one kind of question that it draws on a sheet of its own over the stage: whether an app may
// submit transactions in the background (background.tsx), and whether an app may read the record of what this browser
// sent (signed.tsx). Each kind keeps its own line of questions. THE PERSON IS ASKED ONE THING AT A TIME: of the
// questions that stand first in their lines, the one that came first is drawn, and the other sheet waits, not drawn,
// until that one is done with. A sheet that is up is never taken down for one that came later.
//
// How it is kept, with no change to either keeper of questions:
//   `hearing` is put between the hooks and a keeper: every question is given its place as it comes, before the
//   keeper hears it; one that is over gives its place up.
//   `follow` listens to a keeper: which question stands first in its line is known here the moment it changes,
//   before anything is drawn.
//   `mine` is what a sheet asks when it draws: is the question I would draw the one that came first?
//
// Nothing here runs on a clock: a place is a count, not a time.

/** A question's name among its sheet's: the number of the frame or host that put it, and its own. */
export const whichOf = (of: { session: number; ask: number } | undefined): string => (of ? `${of.session} ${of.ask}` : "");

type Told = { kind: string; session: number; ask: number };
type Keeper = { subscribe(draw: () => void): () => void; snapshot(): { up?: { session: number; ask: number } | undefined } };

export const sheetTurns = () => {
    let last = 0;
    /** The place of each question that is up or waits: by its sheet and its name. */
    const came = new Map<string, number>();
    /** The question each sheet has first in its line now. */
    const first = new Map<string, string>();
    const subs = new Set<() => void>();
    let version = 0;
    const key = (sheet: string, which: string) => `${sheet} ${which}`;
    const has = (sheet: string, which: string) => {
        const was = first.get(sheet) ?? "";
        if (was === which) return;
        // (The one it had is done with: its place is given up.)
        if (was) came.delete(key(sheet, was));
        if (which) first.set(sheet, which);
        else first.delete(sheet);
        version++;
        for (const draw of [...subs]) draw();
    };
    return {
        /**
         * The way `sheet`'s keeper hears its questions (a hook's `…Asks`), with this in between: a question that comes
         * is given its place (said again, it keeps the one it has), and one that is over gives its place up (one a
         * sheet still shows then, to say that its answer was not kept, was the first that came already, and stays so).
         */
        hearing:
            <Event extends Told>(sheet: string, listen: (onEvent: (event: Event) => void) => () => void) =>
            (onEvent: (event: Event) => void): (() => void) =>
                listen((event) => {
                    const at = key(sheet, whichOf(event));
                    if (event.kind.endsWith("-over")) came.delete(at);
                    else if (!came.has(at)) came.set(at, ++last);
                    onEvent(event);
                }),
        /**
         * `sheet`'s keeper is followed: which question stands first in its line is known here whenever it changes. The
         * function returned ends it: that sheet has no question from then on, and none of its has a place.
         */
        follow(sheet: string, keeper: Keeper): () => void {
            const said = () => has(sheet, whichOf(keeper.snapshot().up));
            const stop = keeper.subscribe(said);
            said();
            return () => {
                stop();
                has(sheet, "");
                for (const at of [...came.keys()]) if (at.startsWith(`${sheet} `)) came.delete(at);
            };
        },
        /**
         * Whether it is `sheet`'s turn to draw its question `which`: no other sheet has, first in its line, a question
         * that came before it.
         */
        mine(sheet: string, which: string): boolean {
            const at = came.get(key(sheet, which)) ?? 0;
            for (const [other, its] of first) if (other !== sheet && (came.get(key(other, its)) ?? 0) < at) return false;
            return true;
        },
        subscribe: (draw: () => void) => {
            subs.add(draw);
            return () => void subs.delete(draw);
        },
        /** Another number whenever whose turn it is may be another. */
        snapshot: () => version,
    };
};
export type SheetTurns = ReturnType<typeof sheetTurns>;
