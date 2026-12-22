// WHAT ACTIVITY'S PAGE READS AN ACTION'S ARGUMENTS WITH: the reader Config's page of a pending transaction uses,
// against the schema the action's service publishes. The page (../../site/js/data.js) hands it the schema's text,
// the action's name and the bytes as hex, and is handed one JSON object as text, or the reason there is none.
// Nothing here asks the network for anything or keeps anything.
export { readArgumentsJson } from "@shared/lib/action-arguments";
export type { ArgumentsJson, PublishedSchema } from "@shared/lib/action-arguments";
