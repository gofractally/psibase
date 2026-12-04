// THE RECORDER'S SETTING, and what the page says of changing it
// (gofractally/psibase#2396, #2400; doc/node-files/health-ring.md, "The
// setting"): `GET` and `PUT /native/admin/health/recorder`.
//
// Turning the recorder off is not a pause: the node removes the record's
// file, and the records it held are gone. So the page asks first, and says
// how much history that is. Turning it on makes a new and empty ring.
//
//   {"enabled":true} / {"enabled":false}       the setting
//   ... "removed":true                         the file was removed by this change
//   ... "persisted":false                      the node could not write the setting to its config file: it holds until the node stops
//   409 (a PUT of on, where the span is 0)     the node is set to keep no record
//
// Nothing here asks or draws anything (test/health-recorder.test.mjs).
import { z } from "zod";

import { understood } from "../lib/node-answers.ts";
import { reach } from "./info.ts";

export const RECORDER_ROUTE = "/native/admin/health/recorder";

const Answer = z.object({ enabled: z.boolean(), removed: z.boolean().optional(), persisted: z.boolean().optional() });

export interface Setting {
    /** Whether the record is on. */
    enabled: boolean;
    /** This change removed the record's file. */
    removed: boolean;
    /** The node wrote the setting to its config file; where not, it holds until the node stops. */
    persisted: boolean;
}

/** The node's answer (the parsed JSON of a 200). */
export const settingOf = (answer: unknown): Setting => {
    const said = understood(RECORDER_ROUTE, Answer, answer);
    return { enabled: said.enabled, removed: said.removed === true, persisted: said.persisted !== false };
};

/** What is asked before the record is turned off; `capacity`: the seconds its ring holds. */
export const turnOffQuestion = (capacity: number): string => `Turn the record off? Its history (${reach(capacity)}) is deleted.`;

/** Said after a change the node could not write to its config file. */
export const NOT_PERSISTED = "This holds until the node stops; the node could not write its settings.";

/** Said on a node whose span is 0: nothing on this page turns its record on. */
export const NO_SPAN = "This node is set to keep no health record (health-span is 0): only what arrives while this page is open is shown";
