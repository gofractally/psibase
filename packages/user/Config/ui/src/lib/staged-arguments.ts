// What the page of a pending transaction says of an action's arguments, and
// how it knows whether the list led the person to it.

/**
 * What the page says of an action's arguments it cannot show by name and
 * value (shared-ui/lib/action-arguments.ts reads them with the service's published
 * schema; a service may publish none): how many packed bytes there are
 * (`rawData` is hex) and that they could not be shown. What is not hex is
 * said so, with no number.
 */
export const argumentsWords = (rawData: string): string => {
    if (rawData === "") return "None";
    if (!/^([0-9a-fA-F]{2})+$/.test(rawData)) return "Could not be shown";
    const bytes = rawData.length / 2;
    return `${bytes} packed ${bytes === 1 ? "byte" : "bytes"}, could not be shown`;
};

/** What the list's own press puts in the router's state on its way to a transaction's page. */
export const FROM_LIST = { fromList: true } as const;

/**
 * Whether the page was reached by its address (a link, a typed address, a
 * page another app opened) and not by the list's own press. Asked of the
 * ROUTER'S STATE, which only this app's own navigation sets; an address
 * says nothing here, whatever it carries.
 */
export const broughtByLink = (state: unknown): boolean =>
    !(typeof state === "object" && state !== null && !Array.isArray(state) && (state as { fromList?: unknown }).fromList === true);

/** The line above the buttons for somebody a link brought. */
export const ARRIVED_BY_LINK = "A link brought you to this transaction. Read it before you accept.";
