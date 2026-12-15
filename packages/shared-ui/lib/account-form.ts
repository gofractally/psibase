// Account forms do not need the arithmetic coding model. A base name is a
// canonical label. An app's origin and free signup additionally start with a
// letter. Wire-only subaccount suffixes and debug IDs are not base names.
export const MAX_ACCOUNT_NAME_LENGTH = 24;
export const MAX_SUBACCOUNT = 255;
export const accountNamePattern = new RegExp("^(?=.{1," + MAX_ACCOUNT_NAME_LENGTH + "}$)[a-z0-9]+(?:-[a-z0-9]+)*$");
export const appNamePattern = new RegExp("^(?=.{1," + MAX_ACCOUNT_NAME_LENGTH + "}$)[a-z][a-z0-9]*(?:-[a-z0-9]+)*$");
// A free name has at least 4 characters and a digit; every other name is sold
// at the name market. The one statement of the rule is
// psibase::services::accounts::is_free_account_name
// (rust/psibase/src/services/accounts.rs).
export const freeAccountNamePattern = new RegExp("^(?=.{4," + MAX_ACCOUNT_NAME_LENGTH + "}$)(?=.*[0-9])(?!x-)[a-z][a-z0-9]*(?:-[a-z0-9]+)*$");
export const isAccountName = (name: string): boolean => typeof name === "string" && accountNamePattern.test(name);
