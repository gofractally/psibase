// Signing up is the node's sign-up service's own, on its own pages
// (x-signup; gofractally/psibase#2390): the sign-in page only sends the
// visitor there (main.ts `startSignup`). What is left here is the shape of
// whoever signs a guest login, which signing in still uses.

/** Whoever signs a guest login: a public key (hex DER) and its signature over a text. */
export interface GuestSigner {
    publicKey: string;
    sign(text: string): string | Promise<string>;
}
