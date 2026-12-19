// An account name as its binary number, and back. The library exports it (index.ts), and a page that bundles it
// (the Supervisor; Home; Config) or a script run by node imports THIS FILE by its path. The one statement of the
// encoding is packages/shared-ui/lib/account-codec.ts, which imports nothing and touches no `window`.
export {
    accountName,
    accountNumber,
    accountNumberFromString,
    isAccountName,
    MAX_ACCOUNT_NAME_LENGTH,
} from "../../../../../../shared-ui/lib/account-codec.ts";
