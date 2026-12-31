# setcode

{{#cpp-doc ::SystemService::SetCode}}

## Who gives an account code

`setCode` is sent by the account itself, or by a sender the account consented to, in the same transaction, for exactly that code (`authCode`). `setCodeStaged` is sent by the account that takes the code. This service asks nothing more of the sender.

**Giving an account code is a change of who controls it.** Code an account runs acts as the account with no auth service asked: it can send `accounts::setAuthServ` as the account. So whoever may give an account code may take the whole account. An auth service that asks more for `accounts::setAuthServ` than for an ordinary action therefore asks the same for these actions of this service:

| Action | Why |
| --- | --- |
| `setCode` | after it the account runs the code the sender gave; removing the code is `setCode` too |
| `authCode` | it lets another sender set the account's code |
| `setCodeStaged` | after it the account runs the staged code it took |
| `setFlags` | a flag lets a service write any account's code; sent by this service's own account only, so it is asked of whoever decides for that account |

`auth-sig` asks the account's owner key for them (its active key is refused), and `auth-multi` asks the approvals of its control rule. A consent that can match one of them (the allowed actions of `transact::runAs`) is a consent to a change of control for both, and an acceptance of a staged transaction stands for one of them only where it would stand for `setAuthServ`. An account with one key in both places of `auth-sig` deploys with that key.

**A staged transaction that gives an account code.** An acceptance of a staged transaction does not say with which key it was signed, so under `auth-sig` none stands for these actions. Where an account under `auth-sig` is among those that decide for the sender, a staged transaction with one of these actions does not run: where the account exists already it stays staged, and where the same transaction would have made the account, the acceptance that would have run it is refused. A staged transaction with none of them runs as before, and the same deploy or install signed directly with the owner key goes through.

The other actions are ordinary ones to an auth service. `stageCode` and `unstageCode` store and remove code that no account runs until the account takes it (`setCodeStaged`). `holdCode` and `releaseCode` keep stored code stored for the sender. `setEntry` and `authEntry` name what an account serves (the folder of an app's pages and plugins): the node stores the hash and runs nothing by it.

**An account's owner takes it back from its code** through `transact::asOwner`: `asOwner(setCode(..))` with no code and `asOwner(accounts::setAuthServ(..))` in one transaction, signed with the owner's key alone (see [accounts](accounts.md)).
