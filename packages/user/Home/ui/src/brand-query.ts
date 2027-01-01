// THE DOCK'S QUESTION FOR THE NETWORK'S PROFILE AS THE BUILD PREPARED IT (queries/branding/network-profile.graphql,
// against the schema the branding service publishes: pql-prepared.vite.ts), with psio's maker of its request's bytes
// and reader of its answers' bytes (`loadPrepared`). It takes nothing, so the request is the same bytes whoever asks.
//
// A PART OF THE PAGE BY ITSELF, as the live queries are (prepared.ts): brand.ts fetches it when it asks, so the page
// a person waits for carries neither the query nor psio's reader.
//
// The bytes of packages/user/Branding/service/tests/vectors/branding-pql.json hold both halves (brand-read.test.ts).
import { loadPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import networkProfileQuery from "./queries/branding/network-profile.graphql";

/** `networkProfile`: the content id of the network's profile document; null: the network has none. */
export const NETWORK_PROFILE = loadPrepared<object, { networkProfile?: unknown }>(networkProfileQuery);
