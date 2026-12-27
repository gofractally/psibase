// What the page reads of the candidates from the producers' query service.
//
// THE FAULTS THIS HOLDS OFF: a list that ends at the service's first page (it gives 100 at most, and the account to
// ask the next page after); a question in fields the service does not answer; a refusal read as "no candidates"
// (nobody signed in is refused: `{"data":{"candidates":null},"errors":[..]}`).
import { describe, expect, it, vi } from "vitest";

import { useCandidates as candidatesQuery } from "./use-candidates";

const node = vi.hoisted(() => ({ asked: [] as string[], answers: [] as string[] }));
// (The hook's own read, without React: with `useQuery` played, the hook is a plain function that gives what it
// would hand it, and that is what is run. The node is played at the plugin call that carries the question.)
vi.mock("@tanstack/react-query", () => ({ useQuery: (options: unknown) => options }));
vi.mock("@shared/lib/supervisor", () => ({
    supervisor: {
        functionCall: async (call: { params: string[] }) => {
            node.asked.push(call.params[0]!);
            return node.answers.shift() ?? `{"data":null,"errors":[{"message":"asked more often than the test answers"}]}`;
        },
    },
}));

const read = (answers: object[]) => {
    node.asked = [];
    node.answers = answers.map((answer) => JSON.stringify(answer));
    return (candidatesQuery() as unknown as { queryFn: () => Promise<unknown> }).queryFn();
};
const offer = (account: string) => ({ account, endpoint: `https://${account}.example` });

describe("the candidates, as the page reads them from the producers' query service", () => {
    it("one page that is the last is the list, asked once", async () => {
        expect(await read([{ data: { candidates: { candidates: [offer("alice"), offer("bob")], next: null } } }])).toEqual([
            offer("alice"),
            offer("bob"),
        ]);
        expect(node.asked).toEqual(["{ candidates(first: 100) { candidates { account endpoint } next } }"]);
    });
    it("a page that names the account to go on after is followed, page after page, until none is left", async () => {
        expect(
            await read([
                { data: { candidates: { candidates: [offer("alice"), offer("bob")], next: "bob" } } },
                { data: { candidates: { candidates: [offer("carol")], next: "carol" } } },
                { data: { candidates: { candidates: [], next: null } } },
            ]),
        ).toEqual([offer("alice"), offer("bob"), offer("carol")]);
        expect(node.asked).toEqual([
            "{ candidates(first: 100) { candidates { account endpoint } next } }",
            `{ candidates(first: 100, after: "bob") { candidates { account endpoint } next } }`,
            `{ candidates(first: 100, after: "carol") { candidates { account endpoint } next } }`,
        ]);
    });
    it("a refusal is the service's words, never a list", async () => {
        const refused = { data: { candidates: null }, errors: [{ message: "not authorized: sign in to read the producers" }] };
        await expect(read([refused])).rejects.toThrow(/^not authorized: sign in to read the producers$/);
        expect(node.asked.length).toBe(1);
    });
});
