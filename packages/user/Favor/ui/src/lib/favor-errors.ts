/** The service has no routing key, so no payment route can be sealed or opened. */
export const ROUTING_KEY_MESSAGE =
    "Payments are unavailable: this Favor deployment has no routing key yet. The operator must run deploy.sh.";

/** Plain-language text for errors users cannot act on themselves. */
export function favorErrorMessage(message: string): string {
    return /routing key is not set/i.test(message)
        ? ROUTING_KEY_MESSAGE
        : message;
}
