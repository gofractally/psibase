// Where a plugin's query goes on its service's host, by the content type
// the plugin gave it (psibase_client_plugin::host::door, which this is word
// for word): GraphQL text is POSTed to `/graphql` as it always was; a pql
// request (a GraphQL query compiled against the schema the service
// publishes, answered in pssz) to `/pql`; and the pql schema is fetched
// from `/pql-schema`. A plugin says WHAT it asks of its own service and
// never a path: these are the only doors.
//
// THE REQUEST TO `/pql` SAYS ITS OWN TYPE ON THE WIRE
// (gofractally/psibase#3275): the `Content-Type` of the POST, and of the
// event socket's `query` message, is `PQL` itself, the one name of it
// here. (The answer's type is the service's to say.)

/**
 * A pql request: the body as `psio::graphql::service::request` wrote it.
 * What a plugin hands the host, and the request's type on the wire.
 */
export const PQL = "application/x-pql";
/** The schema the service publishes for pql: asked with an empty body. */
export const PQL_SCHEMA = "application/x-pql-schema";

export type Door = { method: "GET" | "POST"; path: string; contentType?: string };

/** The door of a content type; undefined: `/graphql`, POSTed with the content type as it is. */
export const door = (contentType: string): Door | undefined => {
    switch (contentType) {
        case PQL:
            return { method: "POST", path: "/pql", contentType: PQL };
        case PQL_SCHEMA:
            return { method: "GET", path: "/pql-schema" };
        default:
            return undefined;
    }
};
