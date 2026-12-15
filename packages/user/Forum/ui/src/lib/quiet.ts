// FORUM'S FIELDS THAT TAKE SOMEBODY'S NAME AND ARE NOBODY'S SIGN-IN: who to invite, who the community goes to, who
// to mention. What such a field says to a browser is the library's (common-lib `quiet-field.ts`): Safari drew its
// list of saved accounts over "Invite" while the placeholder said "account name".
import { type FieldWords, quietProps } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { quietProps };

/** Members: who to invite. */
export const INVITE_WORDS: FieldWords = { example: "alice", label: "Who to invite" };
/** Settings: who the community goes to. */
export const NEW_OWNER_WORDS: FieldWords = { example: "alice", label: "New owner" };
/** The composer: who to mention. */
export const MENTION_WORDS: FieldWords = { example: "alice", label: "Who to mention" };
