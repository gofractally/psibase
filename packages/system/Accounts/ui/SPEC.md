# Accounts page: what is designed, and what each item needs

GENERATED from `src/spec-status.ts` by `scripts/write-spec.mjs` (`yarn mock` runs it). Do not edit: change the table and build the mock.

The mock (`yarn mock`, then `mock-dist/index.html`) is the design, complete: nothing is left out of it for not being built.
Its strip has **Build status** (a marker on every item) and **What to build** (this list). The live page shows class **a** only:
an item of class b or c is absent there until it is built, never dead or faked. An item of class h works where the host
offers what it needs (the terminal); in a browser the live page has a plain sentence in its place, saying where it is done.

- **a** works today: 5 items
- **b** needs a call in a client plugin that exists: 18 items
- **c** needs chain support: 15 items
- **h** needs host support (works in the terminal today): 1 items

## What to build

### Chain service change

**Owner and manager of an account**

- Page: Showing another account you may act as, and Back to your own (`page.viewing`)
  - Follows 'Accounts this account owns or manages' (profile.related): the page itself is done.
- Profile: "You can act as this account because you own it / manage it / are a member of its team" (`profile.access.other`)
  - Two slots on the account (owner authority, manager authority) and a query of them. Until then only team membership can be said: accounts plugin -> roles `roles_of` (class b).
- Authority: "Day to day": the manager, as its own team (`authority.manager`)
  - accounts service: a manager slot beside the owner slot, each an authority; routine actions ask the manager, then the owner.
- Authority: "Control": the owner, as its own team (`authority.owner`)
  - As authority.manager. The nearest today is ONE team per account: auth-multi's record (members, approvals_needed, control_needed).
- Authority: Change who manages (name, then a confirming step) (`authority.handover.manager`)
  - The manager slot, and an action of the owner that sets it.
- Authority: Hand over control (name, then a confirming step) (`authority.handover.owner`)
  - The owner slot, and an action of the owner that sets it. The nearest today: `setAuthServ` (old plugin only) and auth-delg's `setOwner`.

**Created date and creator of an account**

- Profile: Created on (date), and by whom (`profile.created`)
  - accounts service: keep the time an account was created and its creator, and answer them in a query.

**Inviter of an account, readable by others**

- Profile: Invited by (`profile.invited`)
  - invite service: a query of the inviter by account. Today `consumed(inviteId, inviter, account)` is told to the inviter's own session only.

**Owner and manager of an account, looked up from the owner's side**

- Profile: Accounts this account owns or manages, each opening its page (`profile.related`)
  - The two slots, and a query by owner and by manager. Today: auth-delg has a `by_owner` index that no query uses; roles `roles_of` lists only accounts whose auth service told the registry.

**A list of an account's passkeys with the day each was added**

- Security: Passkeys / devices, each with the day it was added, this device marked (`security.passkeys`)
  - auth-sig keeps two keys per account (owner, active) and no day for either. A list of keys per account, with when each was added and a label.

**More than one sign-in key per account**

- Security: Add a passkey (`security.passkey.add`)
  - Follows security.passkeys. Today a key is replaced, not added: `setKeys`, `requestOwnerChange`.

**A quantum-safe key as an account's key**

- Security: Key type: Quantum-safe (`security.keytype.quantum`)
  - auth-sig refuses a verifier that is not allowed for the key's type; verify-mld and verify-fn5 exist as services but are no account key type. Allow one, and derive such a key from the passkey.

**An action by which the account itself cancels a recovery**

- Security: Cancel recovery (`security.recovery.cancel`)
  - auth-sig: no action was found by which the account cancels a pending request of its own; only the partner's `reject` ends one. Add it (owner key), then the plugin calls.

**A record of sign-ins and security changes**

- Security: Recent sign-in and security activity (`security.activity`)
  - auth-sig emits no events and nothing records a sign-in. Events for key, partner and recovery changes; sign-ins from the client's own log.

**Weights of a team's members**

- Authority: Advanced: a weight per member and the weight needed (`authority.weights`)
  - auth-multi: a member has a level (view, propose, approve) and every approver counts once. A weight per member and a threshold over weights.

### Plugin call

**In accounts (asking profiles)**

- Profile: Display name, short bio, picture (`profile.about`)
  - accounts plugin: a read that asks the profiles plugin `profile(account)`.
- Profile: Edit the name and the words in place; Save (`profile.about.edit`)
  - accounts plugin: a write that hands its transaction to the profiles plugin `save` (and `set_picture` for the picture).

**In accounts**

- Profile: A person's account, or one that runs a program (opens the Program tab) (`profile.kind`)
  - accounts plugin: a read of setcode's query `code(account)` (accounts is setcode's front). The same call as program.status.
- Security: "Nobody signs in to this account directly", pointing to Authority (`security.indirect`)
  - accounts plugin: a read of its own service's `getAccount(account)` for the auth service an account uses.
- Program: Whether the account runs a program, and since when; "Add a program" where it runs none (`program.status`)
  - accounts plugin: a read of setcode's query `code(account)`. Until then the live page says nothing of it and the button reads "Replace program".

**In accounts (asking auth-sig)**

- Security: Key type cards, the current one marked (`security.keytype`)
  - accounts plugin: a read that asks the auth-sig plugin `status(account)` and maps `sign_in.verifier` to a key type; the list of types the network provides.
- Security: Key type: Standard (P-256) (`security.keytype.standard`)
  - As security.keytype.
- Security: Key type: P-384 (`security.keytype.p384`)
  - As security.keytype. The verifier exists (verify-384, #2554).
- Security: Recovery partner and waiting time (none / set) (`security.recovery`)
  - accounts plugin: a read that asks the auth-sig plugin `status(account)`: `partner`, `pause_seconds`, `freeze_seconds`.
- Security: A recovery is under way: who started it, the time left (`security.recovery.running`)
  - accounts plugin: from the auth-sig plugin's `status`: `state`, `until`, `pending`, `recovery_requests`.

**In auth-sig, and accounts (asking it)**

- Security: Apply the key type picked (`security.keytype.apply`)
  - auth-sig plugin: a write (its new plugin changes nothing yet) that sets the account's keys to the same passkey's key of the type picked, at passkey freshness 0; accounts plugin: the call that asks it.
- Security: Set, change or remove the recovery partner and the waiting time (`security.recovery.set`)
  - auth-sig plugin: writes for the service's `requestPartnerChange` and `requestDelays` (the new plugin has none); accounts plugin: the call that asks it.

**In accounts (asking auth-multi)**

- Authority: A team's members (people or keys) and the approvals it needs (`authority.members`)
  - accounts plugin: a read that asks the auth-multi plugin `record(account)`.
- Authority: Add person or key (the name is checked), Remove, Approvals needed (`authority.members.edit`)
  - accounts plugin: `getAccount` of its own service for the name; the staged team goes to the auth-multi plugin `propose_set_record`.
- Authority: Save changes: both teams as staged, in one sending; sent / waiting for others / failed (`authority.save`)
  - accounts plugin: one write, as authority.members.edit; its outcome (done, or waits) from the proposal's state.
- Authority: Changes waiting for approval, with who has approved (`authority.pending`)
  - accounts plugin: a read that asks the auth-multi plugin `proposals_of(account)`.
- Authority: Approve a change that waits (`authority.pending.approve`)
  - accounts plugin: a write that hands its transaction to the auth-multi plugin `approve(id)`.

**In accounts (asking the host's vault)**

- Authority: Add a key of this device (`authority.members.key`)
  - accounts plugin: a call for a public key derived from this device's passkey, to be a member.

### Host support (works in the terminal today)

**A file chooser for an app's page**

- Program: Choose a file, see it checked, confirm, replace the program (`program.replace`)
  - Works today in the terminal: the terminal view asks for the file in the terminal's own chooser, at a command line and on the terminal page in a browser. On a page in a browser it needs host support: the chooser shown by Home's frame on the plugin's behalf, so the person picks the file there and the plugin reads it (the page never holds the file). Until then the live page shows what it knows of the program and, in the button's place, the sentence "Replacing the program is done from the terminal for now." The page asks once whether a file can be asked for (`chooserOffered`); the host has no call that says what it offers, so the live hooks answer no, and that answer becomes the host's own when it has one.

### Page only (works today)

**Nothing: the accounts plugin answers these**

- Page: Who is signed in, the network's name, Sign in, the time (`page.session`)
- Profile: The account's name and initial (`profile.name`)
- Profile: "You can act as this account because you are signed in as it" (`profile.access.self`)
- Program: Another app asks to replace the program: Allow / Don't allow / Always trust (`program.requests`)
- Program: Trusted apps, each with Remove (`program.trusted`)

## Every item, by screen

| Screen | Item | Class | Needs | Hooks | Evidence |
|---|---|---|---|---|---|
| Page | Who is signed in, the network's name, Sign in, the time (`page.session`) | a: works today |  | `session`, `onSession`, `network`, `links`, `now` | packages/system/Accounts/ui/src/hooks-live.ts (common-lib's clientPlugin: state, onState, networkName) |
| Page | Showing another account you may act as, and Back to your own (`page.viewing`) | c: needs chain support: owner and manager of an account | Follows 'Accounts this account owns or manages' (profile.related): the page itself is done. |  | packages/system/Accounts/include/services/system/Accounts.hpp:29-50 (the account row: accountNum, authService, authSequence, txSequence; no owner, no manager) |
| Profile | The account's name and initial (`profile.name`) | a: works today |  | `profile` | packages/system/Accounts/ui/src/hooks-live.ts (profile: the name asked for) |
| Profile | "You can act as this account because you are signed in as it" (`profile.access.self`) | a: works today |  | `profile` | packages/system/Accounts/ui/src/hooks-live.ts (profile: access is 'self' where the name is the session's) |
| Profile | "You can act as this account because you own it / manage it / are a member of its team" (`profile.access.other`) | c: needs chain support: owner and manager of an account | Two slots on the account (owner authority, manager authority) and a query of them. Until then only team membership can be said: accounts plugin -> roles `roles_of` (class b). | `profile` | packages/system/Accounts/include/services/system/Accounts.hpp:29-50 (the account row: accountNum, authService, authSequence, txSequence; no owner, no manager); packages/system/Roles/client-plugin/api/src/lib.rs:42 (roles_of: the accounts a person may act as) |
| Profile | Display name, short bio, picture (`profile.about`) | b: needs a call in accounts (asking profiles) | accounts plugin: a read that asks the profiles plugin `profile(account)`. | `profile` | packages/user/Profiles/client-plugin/api/src/lib.rs:112 (profile); packages/user/Profiles/client-plugin/api/src/lib.rs:55-64 (Profile: display_name, bio, avatar); doc/src/specifications/app-architecture/client-plugins.md:44 |
| Profile | Edit the name and the words in place; Save (`profile.about.edit`) | b: needs a call in accounts (asking profiles) | accounts plugin: a write that hands its transaction to the profiles plugin `save` (and `set_picture` for the picture). | `saveAbout` | packages/user/Profiles/client-plugin/api/src/lib.rs:137 (save); packages/user/Profiles/client-plugin/api/src/lib.rs:143 (set_picture) |
| Profile | Created on (date), and by whom (`profile.created`) | c: needs chain support: created date and creator of an account | accounts service: keep the time an account was created and its creator, and answer them in a query. | `profile` | packages/system/Accounts/include/services/system/Accounts.hpp:29-50 (the account row: accountNum, authService, authSequence, txSequence; no owner, no manager) |
| Profile | Invited by (`profile.invited`) | c: needs chain support: inviter of an account, readable by others | invite service: a query of the inviter by account. Today `consumed(inviteId, inviter, account)` is told to the inviter's own session only. | `profile` | packages/user/Invite/include/services/user/Invite.hpp:221-225 (consumed: to the inviter's session and nobody else); packages/user/Invite/client-plugin/api/src/lib.rs:154 (made_me: only about the signed-in account, for an id it knows) |
| Profile | A person's account, or one that runs a program (opens the Program tab) (`profile.kind`) | b: needs a call in accounts | accounts plugin: a read of setcode's query `code(account)` (accounts is setcode's front). The same call as program.status. | `profile` | packages/system/SetCode/src/RSetCode.cpp:71 (code(account)); packages/system/Accounts/ui/src/hooks-live.ts (program: not known today) |
| Profile | Accounts this account owns or manages, each opening its page (`profile.related`) | c: needs chain support: owner and manager of an account, looked up from the owner's side | The two slots, and a query by owner and by manager. Today: auth-delg has a `by_owner` index that no query uses; roles `roles_of` lists only accounts whose auth service told the registry. | `profile` | packages/system/Accounts/include/services/system/Accounts.hpp:29-50 (the account row: accountNum, authService, authSequence, txSequence; no owner, no manager); packages/system/AuthDelegate/service-rs/src/lib.rs:29-32 (by_owner); packages/system/Roles/client-plugin/api/src/lib.rs:42 (roles_of) |
| Security | "Nobody signs in to this account directly", pointing to Authority (`security.indirect`) | b: needs a call in accounts | accounts plugin: a read of its own service's `getAccount(account)` for the auth service an account uses. | `security` | packages/system/Accounts/src/RAccounts.cpp:50 (getAccount); packages/system/Accounts/client-plugin/api/src/lib.rs:123-159 (the plugin's calls: none reads the accounts service) |
| Security | Passkeys / devices, each with the day it was added, this device marked (`security.passkeys`) | c: needs chain support: a list of an account's passkeys with the day each was added | auth-sig keeps two keys per account (owner, active) and no day for either. A list of keys per account, with when each was added and a label. | `security` | packages/system/AuthSig/include/services/system/AuthSig.hpp:176-182 (owner, active); packages/system/AuthSig/client-plugin/api/src/lib.rs:21-28 (KeyInfo: verifier, sequence, ending) |
| Security | Add a passkey (`security.passkey.add`) | c: needs chain support: more than one sign-in key per account | Follows security.passkeys. Today a key is replaced, not added: `setKeys`, `requestOwnerChange`. | `addPasskey` | packages/system/AuthSig/include/services/system/AuthSig.hpp:352 (setKeys); packages/system/AuthSig/include/services/system/AuthSig.hpp:363 (requestOwnerChange) |
| Security | Key type cards, the current one marked (`security.keytype`) | b: needs a call in accounts (asking auth-sig) | accounts plugin: a read that asks the auth-sig plugin `status(account)` and maps `sign_in.verifier` to a key type; the list of types the network provides. | `security` | packages/system/AuthSig/client-plugin/api/src/lib.rs:69 (status); packages/system/AuthSig/client-plugin/api/src/lib.rs:23 (KeyInfo.verifier); rust/psibase/src/verifier.rs:38-47 (the verifiers allowed for each key type) |
| Security | Key type: Standard (P-256) (`security.keytype.standard`) | b: needs a call in accounts (asking auth-sig) | As security.keytype. | `security` | rust/psibase/src/verifier.rs:46 (R1_VERIFIERS) |
| Security | Key type: P-384 (`security.keytype.p384`) | b: needs a call in accounts (asking auth-sig) | As security.keytype. The verifier exists (verify-384, #2554). | `security` | rust/psibase/src/verifier.rs:39-42 (VERIFY_384) |
| Security | Key type: Quantum-safe (`security.keytype.quantum`) | c: needs chain support: a quantum-safe key as an account's key | auth-sig refuses a verifier that is not allowed for the key's type; verify-mld and verify-fn5 exist as services but are no account key type. Allow one, and derive such a key from the passkey. | `security` | packages/system/AuthSig/src/AuthSig.cpp:69-73 (verifier is not allowed for this type of key); packages/system/VerifyMlDsa/service/src/lib.rs:1-3 |
| Security | Apply the key type picked (`security.keytype.apply`) | b: needs a call in auth-sig, and accounts (asking it) | auth-sig plugin: a write (its new plugin changes nothing yet) that sets the account's keys to the same passkey's key of the type picked, at passkey freshness 0; accounts plugin: the call that asks it. | `applyKeyType` | packages/system/AuthSig/client-plugin/api/src/lib.rs:9-12 ("It changes nothing yet"); packages/system/AuthSig/include/services/system/AuthSig.hpp:352-363 (setKeys, requestOwnerChange) |
| Security | Recovery partner and waiting time (none / set) (`security.recovery`) | b: needs a call in accounts (asking auth-sig) | accounts plugin: a read that asks the auth-sig plugin `status(account)`: `partner`, `pause_seconds`, `freeze_seconds`. | `security` | packages/system/AuthSig/client-plugin/api/src/lib.rs:46-63 (Status); packages/system/AuthSig/client-plugin/api/src/lib.rs:69 (status) |
| Security | Set, change or remove the recovery partner and the waiting time (`security.recovery.set`) | b: needs a call in auth-sig, and accounts (asking it) | auth-sig plugin: writes for the service's `requestPartnerChange` and `requestDelays` (the new plugin has none); accounts plugin: the call that asks it. | `setRecovery` | packages/system/AuthSig/include/services/system/AuthSig.hpp:367 (requestPartnerChange); packages/system/AuthSig/include/services/system/AuthSig.hpp:371 (requestDelays); packages/system/AuthSig/client-plugin/api/src/lib.rs:9-12 |
| Security | A recovery is under way: who started it, the time left (`security.recovery.running`) | b: needs a call in accounts (asking auth-sig) | accounts plugin: from the auth-sig plugin's `status`: `state`, `until`, `pending`, `recovery_requests`. | `security` | packages/system/AuthSig/client-plugin/api/src/lib.rs:46-63 (Status: state, until, pending, recovery_requests) |
| Security | Cancel recovery (`security.recovery.cancel`) | c: needs chain support: an action by which the account itself cancels a recovery | auth-sig: no action was found by which the account cancels a pending request of its own; only the partner's `reject` ends one. Add it (owner key), then the plugin calls. | `cancelRecovery` | packages/system/AuthSig/include/services/system/AuthSig.hpp:367-414 (the actions: requestPartnerChange … unfreezeWith; none cancels by the account) |
| Security | Recent sign-in and security activity (`security.activity`) | c: needs chain support: a record of sign-ins and security changes | auth-sig emits no events and nothing records a sign-in. Events for key, partner and recovery changes; sign-ins from the client's own log. | `security` | packages/system/AuthSig/include/services/system/AuthSig.hpp (no Events struct); packages/system/Accounts/include/services/system/Accounts.hpp:191-197 (accounts' only events: froze, unfroze) |
| Authority | "Day to day": the manager, as its own team (`authority.manager`) | c: needs chain support: owner and manager of an account | accounts service: a manager slot beside the owner slot, each an authority; routine actions ask the manager, then the owner. | `authority` | packages/system/Accounts/include/services/system/Accounts.hpp:29-50 (the account row: accountNum, authService, authSequence, txSequence; no owner, no manager) |
| Authority | "Control": the owner, as its own team (`authority.owner`) | c: needs chain support: owner and manager of an account | As authority.manager. The nearest today is ONE team per account: auth-multi's record (members, approvals_needed, control_needed). | `authority` | packages/system/Accounts/include/services/system/Accounts.hpp:29-50 (the account row: accountNum, authService, authSequence, txSequence; no owner, no manager); packages/system/MultiAuth/client-plugin/api/src/lib.rs:40-56 (Record) |
| Authority | A team's members (people or keys) and the approvals it needs (`authority.members`) | b: needs a call in accounts (asking auth-multi) | accounts plugin: a read that asks the auth-multi plugin `record(account)`. | `authority` | packages/system/MultiAuth/client-plugin/api/src/lib.rs:238 (record); packages/system/MultiAuth/client-plugin/api/src/lib.rs:27-36 (Member: an account or a key) |
| Authority | Add person or key (the name is checked), Remove, Approvals needed (`authority.members.edit`) | b: needs a call in accounts (asking auth-multi) | accounts plugin: `getAccount` of its own service for the name; the staged team goes to the auth-multi plugin `propose_set_record`. | `accountExists`, `saveAuthority` | packages/system/MultiAuth/client-plugin/api/src/lib.rs:257 (propose_set_record); packages/system/Accounts/src/RAccounts.cpp:50 (getAccount) |
| Authority | Add a key of this device (`authority.members.key`) | b: needs a call in accounts (asking the host's vault) | accounts plugin: a call for a public key derived from this device's passkey, to be a member. | `newKey` | packages/system/MultiAuth/client-plugin/api/src/lib.rs:27-36 (Member may be a key) |
| Authority | Advanced: a weight per member and the weight needed (`authority.weights`) | c: needs chain support: weights of a team's members | auth-multi: a member has a level (view, propose, approve) and every approver counts once. A weight per member and a threshold over weights. | `authority`, `saveAuthority` | packages/system/MultiAuth/client-plugin/api/src/lib.rs:33 (level: view, propose or approve) |
| Authority | Save changes: both teams as staged, in one sending; sent / waiting for others / failed (`authority.save`) | b: needs a call in accounts (asking auth-multi) | accounts plugin: one write, as authority.members.edit; its outcome (done, or waits) from the proposal's state. | `saveAuthority` | packages/system/MultiAuth/client-plugin/api/src/lib.rs:257 (propose_set_record -> the proposal's id) |
| Authority | Change who manages (name, then a confirming step) (`authority.handover.manager`) | c: needs chain support: owner and manager of an account | The manager slot, and an action of the owner that sets it. | `handOver`, `accountExists` | packages/system/Accounts/include/services/system/Accounts.hpp:29-50 (the account row: accountNum, authService, authSequence, txSequence; no owner, no manager) |
| Authority | Hand over control (name, then a confirming step) (`authority.handover.owner`) | c: needs chain support: owner and manager of an account | The owner slot, and an action of the owner that sets it. The nearest today: `setAuthServ` (old plugin only) and auth-delg's `setOwner`. | `handOver`, `accountExists` | packages/system/Accounts/include/services/system/Accounts.hpp:29-50 (the account row: accountNum, authService, authSequence, txSequence; no owner, no manager); packages/system/Accounts/include/services/system/Accounts.hpp:151 (setAuthServ); packages/system/AuthDelegate/service-rs/src/lib.rs:121 (setOwner) |
| Authority | Changes waiting for approval, with who has approved (`authority.pending`) | b: needs a call in accounts (asking auth-multi) | accounts plugin: a read that asks the auth-multi plugin `proposals_of(account)`. | `authority` | packages/system/MultiAuth/client-plugin/api/src/lib.rs:240 (proposals_of); packages/system/MultiAuth/client-plugin/api/src/lib.rs:103-106 (Proposal: approved, rejected, can_still_approve, approvals_needed) |
| Authority | Approve a change that waits (`authority.pending.approve`) | b: needs a call in accounts (asking auth-multi) | accounts plugin: a write that hands its transaction to the auth-multi plugin `approve(id)`. | `approve` | packages/system/MultiAuth/client-plugin/api/src/lib.rs:253 (approve) |
| Program | Whether the account runs a program, and since when; "Add a program" where it runs none (`program.status`) | b: needs a call in accounts | accounts plugin: a read of setcode's query `code(account)`. Until then the live page says nothing of it and the button reads "Replace program". | `program` | packages/system/SetCode/src/RSetCode.cpp:71 (code(account)); packages/system/Accounts/ui/src/hooks-live.ts (program: known false) |
| Program | Choose a file, see it checked, confirm, replace the program (`program.replace`) | h: works in the terminal today; in the browser needs host support: a file chooser for an app's page | Works today in the terminal: the terminal view asks for the file in the terminal's own chooser, at a command line and on the terminal page in a browser. On a page in a browser it needs host support: the chooser shown by Home's frame on the plugin's behalf, so the person picks the file there and the plugin reads it (the page never holds the file). Until then the live page shows what it knows of the program and, in the button's place, the sentence "Replacing the program is done from the terminal for now." The page asks once whether a file can be asked for (`chooserOffered`); the host has no call that says what it offers, so the live hooks answer no, and that answer becomes the host's own when it has one. | `chooserOffered`, `chooseProgram`, `replaceProgram` | packages/system/Accounts/client-plugin/api/src/lib.rs:140 (choose_program); packages/system/Accounts/client-plugin/api/src/lib.rs:146 (replace_program); packages/user/Supervisor/ui/src/host/host.ts:1338-1342 (pick_files, save_file: for the terminal page); packages/system/Accounts/cli-view/src/lib.rs:100 (the terminal view: choose_program); packages/system/Accounts/ui/src/hooks-live.ts (chooserOffered: no) |
| Program | Another app asks to replace the program: Allow / Don't allow / Always trust (`program.requests`) | a: works today |  | `requests`, `pendingRequest`, `answerRequest`, `onPresent`, `onChange` | packages/system/Accounts/client-plugin/api/src/lib.rs:149 (requests); packages/system/Accounts/client-plugin/api/src/lib.rs:152 (pending_request); packages/system/Accounts/client-plugin/api/src/lib.rs:155 (answer_request); packages/system/Accounts/client-plugin/api/src/lib.rs:168-170 (events) |
| Program | Trusted apps, each with Remove (`program.trusted`) | a: works today |  | `trusted`, `distrust` | packages/system/Accounts/client-plugin/api/src/lib.rs:157 (trusted); packages/system/Accounts/client-plugin/api/src/lib.rs:159 (distrust) |
