# Files: a layout to look at before any page is built

The page is built from this (`src/`; where to try it and what differs:
`../DEMO.md`). This is the page at `ipfs.<network>/@<account>/…`
as it is drawn over the client plugin
(`../client-plugin/api/src/lib.rs`), for the owner to change. The page holds no logic: every element below names the
plugin method it calls.

Words a person sees: **files, folder, site, upload, download, unpin,
storage, refund**. Never: content root, handle, chunk, docroot, CID, pin.
(The one exception is "Copy link by content", which shows the long id
only when asked for.)

## 1. Signed in, your own files (`ipfs.<network>/@alice/site/`)

```
+------------------------------------------------------------------------------------------+
|  Files                                                    alice  v   |  fuel ▮▮▮▮▯  82%   |
+------------------------------------------------------------------------------------------+
|  Your files  /  site                                    [ New folder ]  [ Upload files ] |
+----------------------+-------------------------------------------------------------------+
|  FOLDERS             |  ● This folder keeps the files of your website.                   |
|                      |    Open alice.<network>  ↗                                        |
|                      |    It is shown at alice.<network> once it is published. To        |
|                      |    publish it, run psibase files upload --to site or psibase      |
|                      |    files deploy. The address opens the folder's index.html.       |
|  ▾ Your files        +-------------------------------------------------------------------+
|    ▾ site  website   |  Name                         Size      Type              |       |
|        css           |  ---------------------------------------------------------------- |
|        img           |  ▸ css                        folder                      |  ···  |
|    ▸ site-next       |  ▸ img                        folder                      |  ···  |
|    ▸ photos          |    index.html                 4.1 KB    web page          |  ···  |
|                      |    app.js                     212 KB    script            |  ···  |
|                      |    intro.mp4                  38.2 MB   video             |  ···  |
|                      |                                                                   |
|                      |  + - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - +  |
|                      |  :        Drop files or folders here to add them to "site"     :  |
|                      |  + - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - +  |
+----------------------+-------------------------------------------------------------------+
|  Uploading 2 files                                                                       |
|    intro-v2.mp4   ▮▮▮▮▮▮▮▮▮▯▯▯▯▯▯  21.0 of 38.2 MB                           [ Cancel ]  |
|    logo.png       Could not finish: the connection was lost.     [ Continue ] [ Cancel ] |
+------------------------------------------------------------------------------------------+
```

The `···` menu of a row: **Download · Rename · Move to… · Make a copy ·
Copy link · Copy link by content · Unpin**.

| Element | What it calls |
|---|---|
| the page opening at `/@alice/site/` | `open_folder("alice", "/site")` → `Opened { found, mine, site, id }` |
| the file list | `entries(page)`; listed again on the event `folder_changed` |
| the folder tree, a folder opened in it | `open_folder(account, path)`; its children are that folder's `entries` of kind `folder` |
| "● This folder keeps the files of your website" and the mark `website` | `Opened.site` (the folder is `site` or inside it); the link is `<account>.<network>` |
| New folder | `make_folder(path)` |
| a name edited in place (Rename) | `move_to(from, to)` with `to` in the same folder |
| a row dragged onto a folder, or Move to… | `move_to(from, to)` with `to` in the other folder |
| Make a copy | `copy_to(from, to)`: free, whatever is in it (the same content under one more name) |
| Download | `download_open(account, path)` → `Download { size, chunks }`, then `download_chunk(id, i)` for each, written to the file as they come; `download_close(id)` |
| Copy link | no call: `ipfs.<network>/@alice/site/index.html` |
| Copy link by content | no call: `ipfs.<network>/ipfs/<Entry.handle>` |
| Unpin | dialog 3 below |
| files dropped, or Upload files | dialog 2 below |
| the uploads strip | `uploads(page)`; redrawn on the event `upload_changed(id)`; the bar is `Upload.stored` of `Upload.size` |
| Continue (after a failure) | `upload_next(id)` again, then as in dialog 2: what was stored is not sent again |
| Cancel | `upload_cancel(id)` |
| the account menu, the fuel meter | the host's frame, not this app |

## 2. Before an upload: what it will cost

Shown after the files were read once (to know which parts the network
already has) and before anything is sent.

```
+--------------------------------------------------------------+
|  Add 3 files to "site"                                       |
|                                                              |
|    intro-v2.mp4          38.2 MB                             |
|    logo.png              18 KB                               |
|    index.html            4.1 KB     replaces the one there   |
|                                                              |
|  Keep them:  (•) for pages and apps    ( ) for contracts     |
|                                                              |
|  Already stored on the network:       17.4 MB  (not sent)    |
|  New storage:                         20.8 MB                |
|  Estimated cost:                about 12.4830 psi            |
|                                                              |
|  You get this back when you unpin the files, at the price    |
|  of storage on that day.                                     |
|                                                              |
|                              [ Cancel ]   [ Upload ]         |
+--------------------------------------------------------------+
```

| Element | What it calls |
|---|---|
| "Keep them" | the `tier` of `upload_begin`: "for pages and apps" is replicated (every node serves it; no contract reads it), "for contracts" is objective (dearer; needed for a service's code). Changing it asks the estimate again |
| reading each file | `upload_begin(path, size, tier)` → id; `upload_hash(id, bytes)` in pieces, until `Upload.state` is `ready` |
| a whole folder dropped (a site) | each file `upload_begin("", size, tier)` (stored, in no folder yet) and sent as below; then `publish([{ path, handle }], "/site")`: the folders are built and sent, and the site switches in one step |
| "New storage" and "Cost" | `estimate_upload([ids])` → `Cost { bytes, billed, amount }`; where `billed` is false the two cost lines are not shown |
| "Already stored" | the files' sizes less `Cost.bytes` |
| "replaces the one there" | the name is in `entries` |
| Upload | for each id: `upload_next(id)` → `Wanted { offset, length }`; `upload_send(id, offset, those bytes)`; again until `Wanted.done` |
| Cancel | `upload_cancel(id)` for each |

## 3. Before an unpin: what comes back

```
+--------------------------------------------------------------+
|  Unpin "photos"?                                             |
|                                                              |
|  The folder and the 212 files in it leave your files.        |
|  Files that nobody else keeps are removed from the network.  |
|                                                              |
|  Storage released:                    at least 310 MB        |
|  Estimated refund:                    at least 180.2 psi     |
|                                                              |
|                              [ Keep ]   [ Unpin ]            |
+--------------------------------------------------------------+
```

| Element | What it calls |
|---|---|
| the two figures | `estimate_unpin(path)` → `Cost { bytes, amount, complete }`; "at least" is shown when `complete` is false (a large folder); none: the row is gone already, the list is read again |
| Unpin | `unpin(path)` |

## 4. Somebody else's files (`ipfs.<network>/@bob/`), signed in or not

```
+------------------------------------------------------------------------------------------+
|  Files                                                                      [ Sign in ]  |
+------------------------------------------------------------------------------------------+
|  bob's files  /  site                                                                    |
+----------------------+-------------------------------------------------------------------+
|  ▾ bob's files       |  ● This folder keeps the files of bob's website.                  |
|    ▾ site  website   |    Open bob.<network>  ↗                                          |
|        img           +-------------------------------------------------------------------+
|                      |  Name                         Size      Type              |       |
|                      |  ▸ img                        folder                      |       |
|                      |    index.html                 2.0 KB    web page          |  ···  |
+----------------------+-------------------------------------------------------------------+
```

The same page with everything that changes files left out (`Opened.mine`
is false): no New folder, no Upload, no drop target, no uploads strip; a
row's menu is **Download · Copy link · Copy link by content**. Calls:
`open_folder("bob", path)`, `entries(page)`, `download_open("bob", path)`.

## 5. Nothing there, and nobody signed in

```
  ipfs.<network>/@bob/drafts/            ipfs.<network>/   (not signed in)

  +----------------------------------+   +--------------------------------------+
  |  bob has nothing named "drafts" here. |   |  Files                               |
  |                                  |   |                                      |
  |  [ Go to bob's files ]           |   |  Keep files and a website on the     |
  +----------------------------------+   |  network.                            |
                                         |                                      |
  (`open_folder` → `found: false`;       |  [ Sign in ]  to see your files.     |
   an account with no files at all       |                                      |
   reads the same way)                   |  Or look at an account's files:      |
                                         |  [ account name      ] [ Open ]      |
                                         +--------------------------------------+
```

A visitor who is not signed in sees any account's files exactly as in 4
(what the node lets them reach), and is asked to sign in only for what
changes files.

## Limits the page has to say

- A folder holds as many entries as fit one IPFS directory node of
  262,144 bytes (a name, 44 bytes, and the size of what it names in 1 to
  10 bytes, for each entry): about 5000 files with short names, 3900 with
  names of 20 bytes. One more is refused by the chain ("a folder is too large …
  make folders inside it"); the page says so before sending, from the
  names it is about to add.
- A name is at most 255 bytes; a path at most 16 names.
- The Type column is read from the end of the name; a file's type cannot
  be set.
- A file kept "for pages and apps" is stored compressed where that saves
  5% (not pictures, sound, video, archives, fonts or PDF, which are
  compressed already). Its row shows its STORED size and says "stored";
  the summary before an upload has "Stored compressed as:"; a download
  is the file itself (FORMAT.md, "Compressed files").

## For the owner to decide

1. Whether the folder tree is worth its space on a phone, or the path
   line ("Your files / site") is enough there.
2. Whether "Unpin" is the word on the button, or "Remove" with "unpin"
   only in the explanation. (The interface says unpin throughout.)
3. The cost is shown in the billing token's units; the page needs the
   token's name and decimals from somewhere that is not this app (see the
   report on the price query).
4. Whether a second site folder ("site-next" above) gets a "Make this the
   live site" button here once an account can point its website at another
   folder (piece 4), or whether that stays with the app that serves it.
