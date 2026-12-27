import { useQuery } from "@tanstack/react-query";

import QueryKey from "@/lib/query-keys";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { config } from "@shared/lib/plugins";

interface CandidateInfo {
    account: string;
    endpoint: string;
}

interface CandidatesPage {
    candidates: {
        candidates: CandidateInfo[];
        /** The account to ask the next page after; null: these were the last. */
        next: string | null;
    };
}

// The questions as the producers' query service is asked them, a page of
// at most 100 and the page after an account. That service's own tests
// hold these texts to their answers
// (packages/system/Producers/query-service/src/tests.rs): when one
// changes here it changes there.
const FIRST_PAGE = `{ candidates(first: 100) { candidates { account endpoint } next } }`;
const pageAfter = (after: string) =>
    `{ candidates(first: 100, after: "${after}") { candidates { account endpoint } next } }`;

export const useCandidates = () => {
    return useQuery({
        queryKey: QueryKey.candidates(),
        queryFn: async () => {
            // Every candidate: each page is asked when the one before it
            // has come, until the service says there is none after it.
            const all: CandidateInfo[] = [];
            let query = FIRST_PAGE;
            for (;;) {
                const page = await graphqlAuth<CandidatesPage>(
                    config.producers.graphql,
                    query,
                );
                all.push(...page.candidates.candidates);
                if (page.candidates.next === null) return all;
                query = pageAfter(page.candidates.next);
            }
        },
    });
};
