// A SEND THE CHAIN REFUSED FOR WANT OF RESOURCES, SAID AS A PERSON WOULD SAY IT.
//
// A failed call arrives as one text. Where the chain refused the transaction, the text begins with the kind
// "chain: " and goes on with the refusing service's own sentence (the client plugin library's `kind::CHAIN`).
// A REFUSAL FOR WANT OF RESOURCES HAS NO CODE OF ITS OWN: it is that kind, and the sentence
// "<account> has insufficient resource balance". So it is told here by the kind and by those words, in this one
// place; when a refusal carries a code, this is where it is read instead.
//
// The person is told in plain words (`notEnough`); the chain's own sentence is kept for the page's Details
// (`networkSaid`) and is never on the face of the page.

const CHAIN = "chain: ";
const NO_RESOURCES = " has insufficient resource balance";

/** The chain's own sentence where it refused for want of resources; undefined: the call failed for another reason. */
export const wantOfResources = (e: unknown): string | undefined => {
    const message = (e as Error)?.message ?? String(e);
    if (!message.startsWith(CHAIN)) return undefined;
    const sentence = message.slice(CHAIN.length);
    return sentence.includes(NO_RESOURCES) ? sentence : undefined;
};

/** What the person is told. `what`: "this picture", "this change". */
export const notEnough = (what: string) => `Not saved: your account does not have enough resources for ${what} yet.`;

/** What is under Details. */
export const networkSaid = (sentence: string) => `The network said: ${sentence}`;
