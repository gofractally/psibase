// THE DOCK'S LIVE QUERIES AS THE BUILD PREPARED THEM (queries/<app>/*.graphql, pql-prepared.vite.ts), each with
// psio's maker of its request's bytes and reader of its answers' bytes (`loadPrepared`).
//
// A PART OF THE PAGE BY ITSELF: the live hooks fetch it when the first live query is opened (hooks-live.ts), so the
// page a person waits for carries neither the queries nor psio's reader.
import { loadPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import type { Queries } from "./hooks-live";
import providerQuery from "./queries/profiles/provider.graphql";

export const PREPARED: Queries = {
    provider: loadPrepared(providerQuery),
};
