// A QUERY THE NODE DID NOT ANSWER, as a client plugin is told it: the
// failure of kind `refused`, "the node refused the query (<status>):
// <words>". The words are plain: of a run of `serve` that failed (status
// 500: the refusal of doc/consensus/host-api.md, section 16, as JSON, or
// from an older node the words as text) the refusal's words; of a
// service's own error its body as it is. One reader takes them all
// (common-lib refusal.ts). A plugin that matches a refusal's words matches
// them after the colon, as before.
// (The file alone, not the library: this is loaded where there is no page.)
import { failedAnswer } from "../../../../CommonApi/common/packages/common-lib/src/refusal";

import { failure } from "./failure";

/** How many characters of the words a plugin is given. */
export const QUERY_WORDS_SHOWN = 200;

/** The failure for a query answered with `status` and `body` (over HTTP, or as a subscription's answer). */
export const refusedQuery = (status: number, body: string | Uint8Array): string =>
    failure("refused", `the node refused the query (${status}): ${Array.from(failedAnswer(status, body).words).slice(0, QUERY_WORDS_SHOWN).join("")}`);
