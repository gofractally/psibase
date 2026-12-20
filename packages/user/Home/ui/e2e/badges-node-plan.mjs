// HOW FAR A RUN OF badges-node.mjs WALKS, AND HOW ITS LAST LINE SAYS SO. Nothing here needs a chain or a browser:
// badges-node-plan.selftest.mjs holds it, with faults planted.
//
// THE WHOLE WALK is points 1 to 10. A chain on which NO APP SAYS A BADGE can show Home's half of points 1 to 3 only
// (a visitor's page asks nothing; the chain's time is asked once for each "live" of Home's host; each app is asked
// once, as its own view), and point 4 would stop at its first step. For such a chain:
//
//   STOP_AFTER_POINT=3     the walk ends after point 3. Point 4's first step is not attempted, and the last line
//                          says "points 1-3 only": it never reads as the whole walk's line.
//   (not named)            the whole walk.
// Any other value is refused before anything starts: a slip of the hand walks neither more nor less than was meant.

/** The switch's name. */
export const STOP_AFTER = "STOP_AFTER_POINT";
/** The one point the walk can end after. */
const STOP = 3;
/** The whole walk's last point. */
const LAST = 10;

/** The last point to walk, as the run was asked: null, the whole walk. Throws on a value the walk does not know. */
export const lastPointOf = (env) => {
    const said = env[STOP_AFTER];
    if (said === undefined || said === "") return null;
    if (said === String(STOP)) return STOP;
    throw new Error(`${STOP_AFTER}=${said}: the walk ends after point ${STOP}, or (not named) is the whole walk`);
};

/** Whether the part that begins at `point` is walked. */
export const walks = (until, point) => until === null || point <= until;

/** The parts of the walk in their order, each { from: the point it begins at, run }: those that are walked are run, the others are not begun. */
export const walkPoints = async (parts, until) => {
    for (const part of parts) if (walks(until, part.from)) await part.run();
};

/** What is said of the points that were left out; null: none was. */
export const leftOut = (until) => (until === null ? null : `points ${until + 1} to ${LAST}: ${STOP_AFTER}=${until}`);

/** The run's last line. A run that ended early says so in it, and has no count of open lines: it walked none of them. */
export const lastLine = ({ engine, view, until, passed, failed, opened, issue, seconds }) =>
    until === null
        ? `the apps' badges in Home, on a chain, ${engine} ${view}: ${passed} passed, ${failed} failed, ${opened} open (issue ${issue}), ${seconds} s`
        : `the apps' badges in Home, on a chain, ${engine} ${view}, points 1-${until} only (points ${until + 1} to ${LAST} NOT WALKED): ${passed} passed, ${failed} failed, ${seconds} s`;
