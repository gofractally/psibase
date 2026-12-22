# Query transport

[Client plugins](../client-plugins.md) / [What is built](status.md)

- What a plugin asks its own service is opaque to the host and the broker: `host.query` and
  `host.subscribe` take a content type and bytes and give the answer's bytes (today GraphQL
  text and JSON; a compiled query with a packed answer is another content type). Query text
  and answer parsing are in one module per plugin.
- **pql.** A service that
  answers pql (a GraphQL query compiled against the schema it publishes: `POST /pql`,
  answered in pssz; `GET /pql-schema`) parses no GraphQL text. All conversion is in two
  places, and neither a service nor a plugin has any:
  - **The host compiles.** A plugin sends GraphQL text and reads a GraphQL answer (JSON), as
    before (`host::query`, `read`, `read_at`, `subscribe`). The host asks each service once
    whether it publishes a schema; if it does, the host compiles the text, sends the compiled
    query to `/pql` (for a subscription: on the event socket) and writes the answer as JSON;
    if not, the text goes to `/graphql` as it always did. A service that says the query was
    compiled for other field definitions has its schema fetched again and the query sent
    again, once. `host/pql.ts` in the Supervisor (psio's JS client) and `rust/clpsi/src/pql.rs`
    (psio's Rust client); `host/pql-fixture.json` holds what the terminal's host sends and
    reads, and the browser's host is tested to the same bytes.
  - **`http` has a virtual `/graphql`** for what has no host (curl, a script): for a service
    that publishes a pql schema, GraphQL text POSTed to its `/graphql` is compiled on the
    chain (the `http+2` service, `GraphqlProxy`: psio's C++ client), the service's `/pql` is
    asked as the request would have been delivered, and the answer is a GraphQL response.
    A service that answers `/graphql` itself is untouched.

  A published schema is not a promise that it holds every field: a service that answers both
  doors itself (one on its way from text to pql) may have at its own `/graphql` fields its pql
  schema lacks (for example Tokens' `history`, `tokenHistory`, `accepted`). So a
  text that does not compile against the schema the service publishes now is not refused by a
  host: it is sent as text to `/graphql` (a subscription likewise), and the node's virtual
  door, when the text does not compile there either, asks the service's OWN `/graphql` before
  it answers with the compiler's words (only a service with no text door gets those).
  A query compiled before it reaches the host is carried as it is: `application/x-pql` to
  `/pql`, `application/x-pql-schema` (an empty body) is the service's `GET /pql-schema`
  (`host::door` in `rust/psibase_client_plugin`, `host/door.ts` in the Supervisor; the same
  session, floor and block stamp). Forum's query service serves `/pql` and `/pql-schema`
  only; its client plugin sends text. Not run against a node or in a browser yet.
  The query services of Tokens, Nft, Profiles and Contacts serve `/pql` and
  `/pql-schema` only as well (no async-graphql, `serve_graphql` or GraphiQL in them); their
  plugins and pages send the same text as before. For them the psibase Rust library has the
  pql forms of its two pagers: `TableQuery::pql()` and `EventQuery::pql()`
  (`psibase::pql::EventConnection`), the same rows, cursors and `pageInfo` as the
  async-graphql ones. _Not migrated:_ Ipfs (its client plugin fetches a chunk by POSTing
  `application/x-ipfs-chunk` to `/graphql`, and the virtual `/graphql` of a service with a
  pql schema refuses a body that is not GraphQL: that request needs a door first), and after
  it Bridge and Relay. Chain tests only; not run against a node or in a browser.

See `packages/user/Supervisor/ui/src/host/pql.test.ts` for the shared fixture
and `packages/user/Forum/query-service/src/lib.rs` for the service side.
The [plugin schema](queries.md) describes what the view can ask, independently
of how the host reaches the node.
