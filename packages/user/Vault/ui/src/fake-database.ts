// A STAND-IN FOR THE BROWSER'S DATABASE, for the tests of what the vault keeps (store.ts over `indexedDB`): rows by
// their id, in memory. A test puts it in the browser's place: `vi.stubGlobal("indexedDB", fakeDatabase())`.
// IT IS THE ONE STAND-IN THE VAULT'S TESTS SHARE (browser.testkit.ts, which keeps a transaction's steps together),
// over rows of its own: this file holds no stand-in.
import { fakeIndexedDBOver } from "./browser.testkit";

export const fakeDatabase = () => fakeIndexedDBOver(new Map<string, unknown>());
