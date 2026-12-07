# The landing page's apps section (gofractally/psibase#2438)

Shown on `www.<network>` to someone who is signed in, at the top of the home
view's left column, above "Your apps". A visitor who is not signed in sees the
landing page as before: the section is part of the home view, which a visitor
is never shown, and the plugin answers nobody signed in with no apps.

Words a user reads are in the boxes. Everything outside a box is a note.

```
┌────────────────────────────────────────────────────────────────────────────────────┐
│  (logo) Home                                                            ( a )      │
│  ● Live                                                     block 1,204 · 1 s ago  │
│                                                                                    │
│  APPS ON THIS NETWORK                                        ACTIVITY              │
│  ┌──────────────────────────────┐ ┌──────────────────────────────┐  ┌───────────┐ │
│  │ ┌──┐ Files                   │ │ ┌──┐ Favor                   │  │           │ │
│  │ │F │ ipfs.apps.lvh.me        │ │ │F │ favor.apps.lvh.me       │  │   ...     │ │
│  │ └──┘                         │ │ └──┘                         │  │           │ │
│  │ Keep files and folders on    │ │ Pay people through credit    │  └───────────┘ │
│  │ the network, and share them  │ │ you and they give each       │                │
│  │ by a link.                   │ │ other.                       │                │
│  │                       Open → │ │                       Open → │                │
│  └──────────────────────────────┘ └──────────────────────────────┘                │
│  ┌──────────────────────────────┐ ┌──────────────────────────────┐                │
│  │ ┌──┐ Exchange                │ │ ┌──┐ Contacts                │                │
│  │ │E │ exchange.apps.lvh.me    │ │ │C │ contacts.apps.lvh.me    │                │
│  │ └──┘                         │ │ └──┘                         │                │
│  │ Trade tokens with other      │ │ Accounts you gave a name of  │                │
│  │ accounts, at prices you set. │ │ your own, kept on this       │                │
│  │                              │ │ device.                      │                │
│  │                       Open → │ │                       Open → │                │
│  └──────────────────────────────┘ └──────────────────────────────┘                │
│  ┌──────────────────────────────┐                                                 │
│  │ ┌──┐ Profile                 │                                                 │
│  │ │P │ profiles.apps.lvh.me    │                                                 │
│  │ └──┘                         │                                                 │
│  │ Your name and picture, as    │                                                 │
│  │ other accounts see them.     │                                                 │
│  │                       Open → │                                                 │
│  └──────────────────────────────┘                                                 │
│                                                                                    │
│  YOUR APPS                                                                         │
│  (as before)                                                                       │
│  FEATURED APPS                                                                     │
│  (as before)                                                                       │
└────────────────────────────────────────────────────────────────────────────────────┘
```

| Element | From |
|---|---|
| which tiles there are, and their order | `apps(page)` of the landing page's client plugin (`../client-plugin`): those of its fixed list (Files `ipfs`, Favor `favor`, Exchange `exchange`, Contacts `contacts`, Profile `profiles`) that are installed on this network |
| a tile's name and its one line | the same answer (`name`, `about`) |
| the letter mark | the first letter of the name; no image is fetched |
| the address under the name, and where the tile leads | `<app>.<this page's own host less its first label>`, made by the page from `location`; nothing in the plugin's answer is an address |
| the whole tile | one link to `https://<app>.<network>/`; the app opens as the same account (the network's sign-in does that, with no second sign-in) |

- An app that is not installed has no tile. With none installed, or while the
  plugin has not answered, or if it cannot be asked, there is no section at all
  (no heading, no placeholder).
- "Installed" is: the app's site has a front page. The plugin asks that of its
  own service (`www`: `installed(account)`, which asks `sites`) in one query,
  once in a session. There is no registry.
- The first time an app is opened from a tile, the network's sign-in page asks
  "Continue to <app>" with "Continue as <account>": one press, no name and no
  passkey (an app is shown an account only at the visitor's word). After that
  the tile opens the app directly.
- The tiles are two to a row where there is room for two, one to a row on a
  phone (the grid the cards of "Your apps" already use).
