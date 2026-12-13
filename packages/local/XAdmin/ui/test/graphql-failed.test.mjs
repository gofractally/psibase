// What a page shows when a GraphQL query fails (shared-ui/lib/graphql.ts,
// which the admin pages ask through: src/lib/admin-graphql.ts; so does
// XProxy's page). A run of `serve` that failed is answered by the node with
// status 500 and the refusal as JSON (doc/consensus/host-api.md, section
// 16); an older node sends the words as text; a service's own errors keep
// their forms.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { register } from "node:module";
import test from "node:test";

// (The file names its neighbours as the bundler finds them.)
register(
    `data:text/javascript,${encodeURIComponent(`
        const lib = new URL("../../../../user/CommonApi/common/packages/common-lib/src/refusal.ts", ${JSON.stringify(import.meta.url)}).href;
        const stand = "data:text/javascript," + encodeURIComponent("export { failedAnswer } from " + JSON.stringify(lib) + "; export const siblingUrl = (base, service, path) => 'https://' + service + '.node.example' + (path ?? '');");
        export async function resolve(specifier, context, next) {
            if (specifier === "@psibase/common-lib") return { url: stand, shortCircuit: true };
            if (specifier.startsWith("@shared/")) return next(new URL("../../../../shared-ui/" + specifier.slice(8) + ".ts", ${JSON.stringify(import.meta.url)}).href, context);
            return next(specifier, context);
        }
    `)}`,
);
const { graphql } = await import("../../../../shared-ui/lib/graphql.ts");

const hex = (text) => Buffer.from(text).toString("hex");
const ABORT = `{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"${hex("no such account: nobody")}"},"text":"no such account: nobody"}`;
const TIMED_OUT = `{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}`;

const said = (status, body) =>
    graphql("{ thing }", { service: "x-proxy", fetch: async () => new Response(body, { status }) }).then(
        (data) => ({ data }),
        (e) => e.message,
    );

test("a query whose run failed: the plain words", async () => {
    // (a) a service's abort, (b) the node's cause with its words
    assert.equal(await said(500, ABORT), "no such account: nobody");
    assert.equal(await said(500, TIMED_OUT), "transaction timed out");
    // (c) an older node: the words as text; a page of HTML is not words
    assert.equal(await said(500, "no such account: nobody\n"), "no such account: nobody");
    assert.equal(await said(500, "<html>Bad gateway</html>"), "Request failed with status 500");
    assert.equal(await said(500, ""), "Request failed with status 500");
});

test("a service's own errors, and an answer, are read as before", async () => {
    // (d) GraphQL's errors (status 200, and under a failed status), a message, an error, a bare status
    assert.equal(await said(200, `{"errors":[{"message":"Unknown field"}]}`), "Unknown field");
    assert.equal(await said(500, `{"errors":[{"message":"Unknown field"}]}`), "Unknown field");
    assert.equal(await said(400, `{"message":"bad query"}`), "bad query");
    assert.equal(await said(403, `{"error":"not allowed"}`), "not allowed");
    assert.equal(await said(401, "sign-in required"), "Request failed with status 401");
    // The refusal's form under another status is not a refusal.
    assert.equal(await said(400, ABORT), "Request failed with status 400");
    assert.deepEqual(await said(200, `{"data":{"thing":1}}`), { data: { thing: 1 } });
    assert.equal(await said(200, "not json"), "Invalid JSON response");
});
