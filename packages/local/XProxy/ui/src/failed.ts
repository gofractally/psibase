// A request to the node's services that failed, as the page says it:
// the step and the plain words. A run that failed is answered with status
// 500 and the refusal as JSON (doc/consensus/host-api.md, section 16), an
// older node with the words as text, and a service's own error with its
// own status and body: one reader takes all three (common-lib refusal.ts).
import { failedResponse } from "../../../../user/CommonApi/common/packages/common-lib/src/refusal.ts";

export const failed = async (step: string, reply: Response): Promise<Error> =>
    new Error(`${step}: ${(await failedResponse(reply)).words || `the node answered ${reply.status}`}`);
