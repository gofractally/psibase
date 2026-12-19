// Account forms do not need the arithmetic coding model. A base name is a
// canonical label. An app's origin and free signup additionally start with a
// letter. Wire-only subaccount suffixes and debug IDs are not base names.
export const MAX_ACCOUNT_NAME_LENGTH = 24;
export const MAX_SUBACCOUNT = 255;
export const accountNamePattern = new RegExp("^(?=.{1," + MAX_ACCOUNT_NAME_LENGTH + "}$)[a-z0-9]+(?:-[a-z0-9]+)*$");
export const appNamePattern = new RegExp("^(?=.{1," + MAX_ACCOUNT_NAME_LENGTH + "}$)[a-z][a-z0-9]*(?:-[a-z0-9]+)*$");
export const freeAccountNamePattern = new RegExp("^(?=.{8," + MAX_ACCOUNT_NAME_LENGTH + "}$)(?!x-)[a-z][a-z0-9]*(?:-[a-z0-9]+)*$");
export const isAccountName = (name: string): boolean => typeof name === "string" && accountNamePattern.test(name);
