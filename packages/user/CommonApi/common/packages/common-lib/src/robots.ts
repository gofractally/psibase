// THE ROBOTS' PARTS, FETCHED WHERE A ROBOT IS DRAWN. The parts are a large file of outlines (robot-parts.ts): a page
// that draws no robot never loads it. A page that does asks here, once, and hands what it gets to `personCoin`
// (`robots`) or to `namePreview`.
//
// This is the only file that names the parts' file as something to fetch. A build that must be one file (a mock)
// imports robot-parts.ts itself and does not import this one.
import type { RobotParts } from "./robot-parts.ts";

let asked: Promise<RobotParts> | undefined;

/** The robots' parts: fetched at the first call, the same answer at every later one. A fetch that failed is tried again at the next call. */
export const robotParts = (): Promise<RobotParts> =>
    (asked ??= import("./robot-parts.ts").then(
        (parts) => parts.ROBOT_PARTS,
        (failed) => {
            asked = undefined;
            throw failed;
        },
    ));
