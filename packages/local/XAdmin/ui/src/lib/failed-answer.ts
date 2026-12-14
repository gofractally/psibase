// WHAT A FAILED ANSWER SAID, for the admin pages. A request the node or one
// of its services could not answer comes back in one of three forms:
// - status 500 and THE REFUSAL (doc/consensus/host-api.md, section 16): the
//   run of the service that was to answer failed; the node says who failed
//   it and with what words, as JSON;
// - status 500 and words (a node that does not build that object);
// - the service's own error, with its own status and body.
// One reader takes all three (common-lib refusal.ts, `failedResponse`);
// this file only says what the admin pages put where there are no words.

import { failedResponse } from "../../../../../user/CommonApi/common/packages/common-lib/src/refusal.ts";

/** The plain words of an answer that is not ok; with none, its status. */
export const failedWords = async (reply: Response): Promise<string> =>
    (await failedResponse(reply)).words || `The node answered ${reply.status}.`;

/** `what` and why, for a step that failed: "Failed to install service x: the words". */
export const failedStep = async (what: string, reply: Response): Promise<string> => {
    const { words } = await failedResponse(reply);
    return `${what}: ${words || `the node answered ${reply.status}`}`;
};
