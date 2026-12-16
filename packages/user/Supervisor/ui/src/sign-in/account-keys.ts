// The account's keys are derived on the vault's origin, not here
// (gofractally/psibase#2334: Vault/ui/src/passkey/account-keys.ts). What is
// left under this name is what the host of client plugins (../host/) asks
// of it, which is no key: an account's number from its name.
export { accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
