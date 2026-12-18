# Contacts: the page at `contacts.<network>` (a layout to review; NOT built)

gofractally/psibase#2436. This is a mock for the owner to look at before any page is built.
The page is a view of the app's client plugin (`../client-plugin`, interface in
`../client-plugin/api`): it holds no logic, keeps nothing, and every element below names
the one method of the plugin it calls. The terminal view (`../cli-view`) already shows the
same things from the same methods.

Words a user reads are in the boxes. Everything outside a box is a note for the reviewer.

## 1. The list

```
┌──────────────────────────────────────────────────────────────────────────────────┐
│  Contacts                                                    alice ▾             │
│  3 contacts · kept on this device only                                           │
│                                                                                  │
│  [ Find by nickname…            ]                      [ Add a contact ]  [ ⋯ ]  │
│                                                                                  │
│  ┌────┐  Aunt Carol                                                              │
│  │ 🖼 │  carol · Carol Jones                                                     │
│  └────┘  lives in Lyon                                                           │
│  ────────────────────────────────────────────────────────────────────────────    │
│  ┌────┐  Buddy                                                                   │
│  │ 🖼 │  bob · Robert Paulson                                                    │
│  └────┘  owes me lunch                                                           │
│  ────────────────────────────────────────────────────────────────────────────    │
│  ┌────┐  dave                                                                    │
│  │ d  │  dave                                                                    │
│  └────┘                                                                          │
│                                                                                  │
│                              [ Show more ]                                       │
│                                                                                  │
│  Names and pictures come from Profiles.                  [ Stop showing them ]   │
└──────────────────────────────────────────────────────────────────────────────────┘
```

What the page shows it WATCHES: a live query of the plugin (`live`, prepared when the page is
built: `src/queries/*.graphql`), answered now and again whenever what it selects changes. What
the person does is a call that answers nothing to draw. The page has no call that reads.

| Element | Watches / calls |
|---|---|
| "3 contacts", the line about names and pictures | the list's query: `status { … }` |
| the rows, in the order shown (nickname, or the account where there is none; then account) | the list's query: `contacts(skip: 0, first: 20)` |
| "Show more" (only while there are more: fewer rows than `total`) | the same query with `first` 20 more (several windows of at most 200 where more is shown) |
| "Find by nickname…", as the user types | the same query with `prefix` |
| "Not live" beside the count | only while an answer says changes made elsewhere do not arrive by themselves (`followed: false`) |
| a row's first line | the nickname; the account's name where there is none |
| a row's second line | the account, then what the account says its name is (`display_name`), if known |
| a row's third line | the note |
| the picture | `avatar` (a picture served by Profiles) if known; otherwise the first letter of the name shown |
| pressing a row | opens "Change a contact" (section 3) |
| "Add a contact" | opens "Add a contact" (section 3) |
| "⋯" | a short menu: "Save my contacts as a file", "Bring in a saved list", "Apps that may look up names" (sections 4, 6) |
| what was done (added, changed, removed, turned on) | is shown when the list's query says so, never from a call's own return |

Names and pictures (`display_name`, `avatar`) are another app's data. They are absent until
the user turns them on, and absent whenever Profiles does not give them: the list never
waits for them. The line at the bottom is one of:

```
  Show the name and picture each account gave itself?          [ Show them ]
  Names and pictures come from Profiles.                       [ Stop showing them ]
  Profiles has not let Contacts read names and pictures yet.   [ Go to Profiles ]
```

"Show them" and "Stop showing them" call `show_profiles(true / false)`. Turning it on makes
Profiles ask the user, once, in Profiles, whether Contacts may read; on a web page that
means going to Profiles' page and coming back ("Go to Profiles").

## 2. Nobody yet (the empty list)

```
┌──────────────────────────────────────────────────────────────────────────────────┐
│  Contacts                                                    alice ▾             │
│                                                                                  │
│                         You have no contacts yet.                                │
│                                                                                  │
│      A contact is an account you gave a name of your own, so that you can        │
│      find it again and recognise it. Your contacts are kept on this device       │
│      only. Nobody else can see them, and they are not stored on the network.     │
│                                                                                  │
│                           [ Add a contact ]                                      │
│                                                                                  │
│      Used Contacts on another device?   [ Bring in a saved list ]                │
│                                                                                  │
│      Contacts you kept with the old Profiles page are not carried over.          │
│      Add them again here.                                                        │
└──────────────────────────────────────────────────────────────────────────────────┘
```

Shown when the list's query says `status.contacts` is 0. Signed out, the page says only "Sign in to see your
contacts." with the client's own sign-in.

The last two lines are there because the old list cannot be read from here (see "The old
list" at the end). If the owner decides on a way to carry it over, they go.

## 3. Add a contact / Change a contact

```
┌──────────────────────────────────────────────┐   ┌──────────────────────────────────────────────┐
│  Add a contact                               │   │  Change a contact                            │
│                                              │   │                                              │
│  Account                                     │   │  Account                                     │
│  [ bob                                    ]  │   │  bob                                         │
│                                              │   │                                              │
│  Nickname (only you see it)                  │   │  Nickname (only you see it)                  │
│  [ Buddy                                  ]  │   │  [ Buddy                                  ]  │
│                                              │   │                                              │
│  Note (only you see it)                      │   │  Note (only you see it)                      │
│  [ owes me lunch                          ]  │   │  [ owes me lunch                          ]  │
│                                              │   │                                              │
│  There is no account named bbo on this       │   │  Added on 4 December 2026                    │
│  network.                                    │   │                                              │
│                                              │   │  [ Remove ]            [ Cancel ]  [ Save ]  │
│                      [ Cancel ]  [ Add ]     │   └──────────────────────────────────────────────┘
└──────────────────────────────────────────────┘
```

| Element | Calls |
|---|---|
| "Add" | `add(account, nickname, note)` |
| "Save" | `edit(account, nickname, note)` |
| "Remove", then "Remove bob from your contacts?  [ Keep ] [ Remove ]" | `remove(account)` |
| the form filled for a change | `contact(account)` |
| the sentence under the fields | the `text` of the answer when it is not done; the page writes none of these itself |

The sentences the plugin gives (the page shows them as they are):

- "“Bob Smith” is not a name an account can have."
- "There is no account named bbo on this network."
- "bob is in your contacts already."
- "You already call carol “Buddy”. A nickname is one contact's."
- "“carol” is the name of another account. Choose a nickname that is not an account's name."
- "A nickname is at most 40 characters." / "A note is at most 280 characters."
- "Your list holds 1000 contacts, and that is the most."

## 4. Saving the list and bringing it in (how it moves to another device)

```
┌──────────────────────────────────────────────┐   ┌──────────────────────────────────────────────┐
│  Save my contacts as a file                  │   │  Bring in a saved list                       │
│                                              │   │                                              │
│  Your contacts are kept on this device       │   │  Choose the file you saved from Contacts     │
│  only. To have them on another device,       │   │  on another device.                          │
│  save them as a file here and bring the      │   │                                              │
│  file in there.                              │   │  [ Choose a file… ]   contacts.json          │
│                                              │   │                                              │
│  Anyone who has the file can read your       │   │  If a contact is already in your list:       │
│  contacts' names and notes.                  │   │   (•) keep mine                              │
│                                              │   │   ( ) use what the file says                 │
│                   [ Cancel ]  [ Save file ]  │   │                                              │
└──────────────────────────────────────────────┘   │                  [ Cancel ]  [ Bring in ]    │
                                                   └──────────────────────────────────────────────┘

┌──────────────────────────────────────────────┐
│  Brought in                                  │
│                                              │
│  12 added, 3 you already had, 2 left out.    │
│                                              │
│  Left out:                                   │
│   oldfriend   There is no account named      │
│               oldfriend on this network.     │
│   erin        You already call bob “Buddy”.  │
│               A nickname is one contact's.   │
│                                              │
│                                    [ Done ]  │
└──────────────────────────────────────────────┘
```

| Element | Calls |
|---|---|
| "Save file" | `export_list()`; the page hands the text to the browser to save as `contacts.json` |
| "Bring in" | the page reads the chosen file as text; `import_list(text, replace)` (`replace` is "use what the file says") |
| "Brought in" | the answer: `added`, `changed`, `kept`, and `skipped` with the plugin's sentence for each |
| a file that is not a list | the answer's `text`, e.g. "That text is cut off or was changed: it cannot be read as a list of contacts." |

The file is plain JSON a person can read. `import_list` also takes plain lines
(`account, nickname, note`), so a list typed by hand works.

## 5. Another app asks for a contact ("pick a contact")

An app (say `shop`) calls `pick()` on this plugin. The user is brought to Contacts, which
is the only app that can show the list; the app that asked gets one account and nothing
else. The browser's address bar says `contacts.<network>`; the terminal client's frame says
who asked.

```
┌──────────────────────────────────────────────────────────────────────────────────┐
│  Contacts                                                    alice ▾             │
│                                                                                  │
│  shop asks you to choose a contact                                               │
│  shop gets the account of the one you choose, and nothing else:                  │
│  not your list, no nickname, no note.                                            │
│                                                                                  │
│  [ Find by nickname…            ]                                                │
│                                                                                  │
│  ┌────┐  Aunt Carol                                                              │
│  │ 🖼 │  carol · Carol Jones                                          [ Choose ] │
│  └────┘                                                                          │
│  ────────────────────────────────────────────────────────────────────────────    │
│  ┌────┐  Buddy                                                                   │
│  │ 🖼 │  bob · Robert Paulson                                         [ Choose ] │
│  └────┘                                                                          │
│                                                                                  │
│                                                         [ Don't choose anyone ]  │
└──────────────────────────────────────────────────────────────────────────────────┘
```

| Element | Calls |
|---|---|
| what is asked (which app) | watched: `request(id)`; the id comes with the page's address (browser) or from the client (`present`) |
| the rows, the search | the list's query as in section 1 (notes are not shown here: somebody may be looking on) |
| "Choose" | `choose(id, account)` |
| "Don't choose anyone" | `choose(id, "")` |
| afterwards | the user is back in the app that asked (browser: the page goes back to it; terminal: the client does) |

A request that could not be shown when it was made waits, and the list page says so above
the list (`requests(page)`):

```
│  Waiting for you                                                                 │
│   shop asks you to choose a contact                                 [ Choose ]   │
│   market asks to look up names in your contacts                     [ Decide ]   │
```

## 6. Another app asks to look up names

An app that lets the user type "Buddy" where an account goes calls `resolve("Buddy")`. That
does not show it the list, but an app allowed to ask could try one name after another, so
the user is asked once for each app, here.

```
┌──────────────────────────────────────────────────────────────────────────────────┐
│  Contacts                                                    alice ▾             │
│                                                                                  │
│  shop asks to look up names in your contacts                                     │
│                                                                                  │
│  When you type a name in shop, it can ask Contacts which account you mean:       │
│  an account's name, or a nickname you gave a contact.                            │
│                                                                                  │
│  shop never gets your list and never a note. It could, though, try one name      │
│  after another. You can take this back here at any time.                         │
│                                                                                  │
│  If you say no, you type account names in shop yourself.                         │
│                                                                                  │
│                                              [ Don't allow ]  [ Allow shop ]     │
└──────────────────────────────────────────────────────────────────────────────────┘

┌──────────────────────────────────────────────────────────────────────────────────┐
│  Apps that may look up names in your contacts                                    │
│                                                                                  │
│   market        since 2 December 2026                         [ Take it back ]   │
│                                                                                  │
│  An app that is not here is asked about the first time it wants to.              │
└──────────────────────────────────────────────────────────────────────────────────┘
```

| Element | Calls |
|---|---|
| what is asked | watched: `request(id)` |
| "Allow shop" / "Don't allow" | `answer_request(id, true / false)` |
| "Apps that may look up names" | watched while it is open: `permissions` |
| "Take it back" | `revoke(app)` |

## What the page does not have

- No "send tokens" or "message" buttons on a contact. The old page had them, and they
  reached into other apps' pages. The direction is the other way now: the wallet asks
  Contacts for a contact (`pick`), Contacts does not know the wallet.
- No email or phone number fields (the old list had them). They go into the note when an
  old list is brought in. Whether a contact is more than an account, a nickname and a note
  is an open question in the issue.
- No count beyond the user's own list, and no list of anybody else's contacts: there is
  nothing on the network to ask.

## The old list

The old list is kept by the legacy Profiles plugin in the browser's key-value store of the
legacy Supervisor (encrypted, under the legacy host's own keys). A client plugin reaches
only its own tables through the new host, and a client plugin never calls a legacy plugin
(the spec's "While legacy plugins exist"), so the new app CANNOT read it, and no page that
showed it is left (Homepage is in `packages/deprecated`). So in this version the old list
is not carried, and the empty state says so.

If it should be carried once: the one place that can read it is a page that still talks to
the legacy Supervisor. Such a page could call the legacy `profiles` plugin's `contacts.get`
and hand the result to `import_list` (which already takes that form: an array of
`account`, `nickname`, `email`, `phone`). That is a page reaching into two systems, for a
single button ("Bring in my old contacts"), to be removed with the legacy plugin; it is the
owner's call whether it is worth it.
