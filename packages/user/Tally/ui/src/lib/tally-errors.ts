/** The service has no routing key, so no payment route can be sealed or opened. */
export const ROUTING_KEY_MESSAGE =
    "Payments are unavailable: this Tally deployment has no routing key yet. The operator must run deploy.sh.";

export const NO_ROUTE_TITLE = "No route found";
export const NO_ROUTE_DETAIL =
    "Check your credit for the IOUs you send and receive, or try a smaller amount. A neighbour can forward your swap through other pools, so you don’t need a credit line with every owner.";
export const NO_ROUTE_MESSAGE = `${NO_ROUTE_TITLE}. ${NO_ROUTE_DETAIL}`;

/**
 * The query service wraps errors as `Graphql query error: [{"message": ...}]`.
 * Return just the messages.
 */
export function graphqlErrorText(message: string): string {
    const match = message.match(/^\s*Graphql query error:\s*(\[[\s\S]*\])\s*$/);
    if (!match) return message;
    try {
        const list: unknown = JSON.parse(match[1]);
        if (!Array.isArray(list)) return message;
        const messages = list
            .map((e) =>
                e && typeof e === "object" && "message" in e
                    ? String((e as { message: unknown }).message)
                    : "",
            )
            .filter(Boolean);
        return messages.length > 0 ? messages.join("; ") : message;
    } catch {
        return message;
    }
}

/** Plain-language text for errors users cannot act on themselves. */
export function tallyErrorMessage(message: string): string {
    const text = graphqlErrorText(message);
    if (/routing key is not set/i.test(text)) return ROUTING_KEY_MESSAGE;
    if (/^no path\b/i.test(text.trim())) return NO_ROUTE_MESSAGE;
    return text;
}
