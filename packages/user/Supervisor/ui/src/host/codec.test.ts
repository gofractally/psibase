// @vitest-environment node
// WHAT `socketCodec.pack` PUTS IN A MESSAGE BESIDE A QUERY: the token, the filters, an unsubscribe, each alone and
// together. A host's first request on a connection is the token with the filters (events.ts `opened`), and the walk
// of a sign-in that ended (e2e/token-ended.mjs) sends a token alone and a token with a query through these records.
//
// THE FAR SIDE IS THE NODE'S RECORD, declared here as packages/local/XEvents XEvents.hpp declares it
// (`EventSocketRequest`, `EventFilterRequest`, `EventQueryRequest`: a query's body is a string there). codec.ts
// gives out no reader of a request, so each message is read back by that record; nothing is compared with bytes
// written by hand.
//
// A QUERY'S BODY, as text and as bytes, is held in host-pql.test.ts ("a query packed for the event socket
// (codec.ts)"), not here.
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { BLOCK_EVENT_BIT, KIND_HISTORY, KIND_UI, socketCodec } from "./codec";

const { record, optional, list, utf8, u8, u32, u64 } = psio;
const NodesFilter = record("EventFilterRequest", { service: u64, mask: optional(u64), kinds: optional(u8) });
const NodesQuery = record("EventQueryRequest", { sub: u32, service: u64, target: utf8, method: optional(utf8), contentType: optional(utf8), body: optional(utf8), mask: optional(u64), kinds: optional(u8) });
const NodesRequest = record("EventSocketRequest", { token: optional(utf8), unsubscribe: optional(list(u64)), subscribe: optional(list(NodesFilter)), query: optional(NodesQuery) });
/** A packed message as the node reads it: a member that was not said is null. */
const nodeReads = (packed: Uint8Array) => NodesRequest.decode(packed);

const TOKEN = "a-token";
/** The filter a host always has: the node's block event. */
const BLOCKS = { service: 7n, mask: BLOCK_EVENT_BIT, kinds: KIND_UI };
const OTHER = { service: 9n, mask: 5n, kinds: KIND_UI | KIND_HISTORY };
const QUERY = { sub: 3, service: 11n, target: "/graphql", body: "{ q }" };
/** That query as the node reads it: no method, no content type, no bits and no kinds are said. */
const QUERY_READ = { ...QUERY, method: null, contentType: null, mask: null, kinds: null };

describe("what the event socket's codec packs beside a query (codec.ts)", () => {
    it("a token alone: the message is the token and nothing else", () => {
        expect(nodeReads(socketCodec.pack({ token: TOKEN }))).toEqual({ token: TOKEN, unsubscribe: null, subscribe: null, query: null });
    });
    it("an EMPTY token is said as an empty token (the node reads it as signed out), and no token is not said at all", () => {
        expect(nodeReads(socketCodec.pack({ token: "" })).token).toBe("");
        expect(nodeReads(socketCodec.pack({ unsubscribe: [9n] })).token).toBeNull();
    });
    it("a connection's first request: the token, and each filter with its service, its bits and its kinds", () => {
        expect(nodeReads(socketCodec.pack({ token: TOKEN, subscribe: [BLOCKS, OTHER] }))).toEqual({ token: TOKEN, unsubscribe: null, subscribe: [BLOCKS, OTHER], query: null });
    });
    it("a token WITH a query: both are in the one message", () => {
        expect(nodeReads(socketCodec.pack({ token: TOKEN, query: QUERY }))).toEqual({ token: TOKEN, unsubscribe: null, subscribe: null, query: QUERY_READ });
    });
    it("an unsubscribe alone: the services it names and nothing else", () => {
        expect(nodeReads(socketCodec.pack({ unsubscribe: [9n, 11n] }))).toEqual({ token: null, unsubscribe: [9n, 11n], subscribe: null, query: null });
    });
    it("every member in one message: each is in it as given", () => {
        expect(nodeReads(socketCodec.pack({ token: TOKEN, unsubscribe: [9n], subscribe: [BLOCKS], query: QUERY }))).toEqual({ token: TOKEN, unsubscribe: [9n], subscribe: [BLOCKS], query: QUERY_READ });
    });
});
