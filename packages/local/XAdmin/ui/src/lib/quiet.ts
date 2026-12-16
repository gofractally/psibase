// THE NODE ADMIN'S FIELDS THAT TAKE AN ACCOUNT'S NAME AND ARE NOBODY'S SIGN-IN: the producer's name at Create and in
// the configuration, who may connect as a peer, who is a node admin, the sign-up account, a quota's identity. What
// such a field says to a browser is the library's (common-lib `quiet-field.ts`): Safari drew its list of saved
// accounts over the producer's name at Create. (The admin's own sign-in, admin-login, is a sign-in and is not here.)
import { type FieldWords, leaveField, quietProps, quietWords } from "../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietProps };

/** Create: the name the producer's NEW account is to have. */
export const NEW_PRODUCER_WORDS: FieldWords = { example: "prod" };
/** Configuration: the producer this node produces as (its label points at the id). */
export const NODE_PRODUCER_WORDS: FieldWords = { example: "prod", id: "block-producer" };
/** Peers: who may open an incoming connection (its label points at the id). */
export const PEER_WORDS: FieldWords = { example: "alice", id: "peer-who" };
/** Sign-up settings: who invites (its label points at the id). */
export const INVITER_WORDS: FieldWords = { example: "alice", id: "signup-inviter" };
/** Usage: whose quota. An identity is `<kind>:<who>`; the example is of the other kind, and the line above says both. */
export const QUOTA_WORDS: FieldWords = { example: "ip:192.0.2.1" };
/**
 * Node admins: who to add. The field is the shared `FieldAccountExisting`, which this page cannot make quiet (it
 * sets `name="account"` itself, for the sign-in pages that also use it): only its placeholder is this page's, and
 * it is an example.
 */
export const ADMIN_EXAMPLE = quietWords({ example: "alice" }).example;
