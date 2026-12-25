// What the page reads when the billing service REFUSES the list it asked for.
//
// THE FAULT THIS HOLDS OFF: a refusal read as an answer with nothing in it. The service writes a refused field as
// null beside its error (`{"data":{"resourceProviders":null},"errors":[..]}`: a service that answers compiled
// queries, gofractally/psibase#3079), where one that parsed query text itself wrote all of `data` as null. Either
// way the read fails in the service's own words, which is what the page is then given to show: never a list, and
// never an empty one. (Both refusals are answers recorded from a chain.)
import { describe, expect, it, vi } from "vitest";

import { useResourceProviders as providersQuery } from "./use-resource-providers";

const node = vi.hoisted(() => ({ answer: "" }));
// (The hook's own read, without React: with `useQuery` played, the hook is a plain function that gives what it
// would hand it, and that is what is run.)
vi.mock("@tanstack/react-query", () => ({ useQuery: (options: unknown) => options }));
vi.mock("@shared/lib/supervisor", () => ({ supervisor: { functionCall: async () => node.answer } }));

const read = (answer: string) => {
    node.answer = answer;
    return (providersQuery() as unknown as { queryFn: () => Promise<unknown> }).queryFn();
};
const error = `"errors":[{"message":"hex: non-hex character","locations":[{"line":1,"column":3}],"path":["resourceProviders"]}]`;

describe("the registered providers, as the page reads them from the billing service", () => {
    it("an answer is the list", async () => {
        const provider = { provider: "prod", app: "x-portal", accepted: ["usd", "eur"], endpoint: "https://x-portal.prod.example.com" };
        expect(await read(JSON.stringify({ data: { resourceProviders: { edges: [{ node: provider }] } } }))).toEqual([provider]);
    });
    it("a refusal is the service's words, whether the whole answer is null or the list is null beside its error", async () => {
        for (const refused of [`{"data":null,${error}}`, `{"data":{"resourceProviders":null},${error}}`])
            await expect(read(refused), refused).rejects.toThrow(/^hex: non-hex character$/);
    });
});
