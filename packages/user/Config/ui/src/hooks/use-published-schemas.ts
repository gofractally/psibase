import { useQueries } from "@tanstack/react-query";

import { RPCError, getText, proxyUrl } from "@psibase/common-lib";

import type { PublishedSchema } from "@shared/lib/action-arguments";
import QueryKey from "@/lib/query-keys";

/**
 * The schema `service` published, as `packages` serves it (the one
 * `psibase` packs an action's arguments with). "Not found" is an answer:
 * the service published none.
 */
export const getPublishedSchema = async (
    service: string,
): Promise<PublishedSchema> => {
    try {
        const text = await getText(
            proxyUrl(
                "packages",
                `/schema?service=${encodeURIComponent(service)}`,
            ),
        );
        return { state: "published", text };
    } catch (error) {
        if (error instanceof RPCError && error.status === 404)
            return { state: "none" };
        return {
            state: "failed",
            why: error instanceof Error ? error.message : String(error),
        };
    }
};

/** What each of `services` published, by service. */
export const usePublishedSchemas = (
    services: string[],
): Record<string, PublishedSchema> => {
    const asked = Array.from(new Set(services));
    const answers = useQueries({
        queries: asked.map((service) => ({
            queryKey: QueryKey.publishedSchema(service),
            queryFn: () => getPublishedSchema(service),
            staleTime: 60_000,
        })),
    });
    return Object.fromEntries(
        asked.map((service, i): [string, PublishedSchema] => [
            service,
            answers[i].data ?? { state: "loading" },
        ]),
    );
};
