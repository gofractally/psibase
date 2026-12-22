# Files and commands

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md)

## The user's own files

A client plugin and a view have no file system (principle 4: only the host touches the
outside). A file of the device reaches an app in one way: **the user chooses it in the
HOST's own chooser, and the plugin is given a number that stands for it.** These are host
services of a client plugin (`psibase_client_plugin::host`); a view has none of them, and
asks its plugin.

| Service                                                                   | What it does                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pick_files(PickOptions { title, multiple, files, folders }) -> [Picked]` | the host shows its chooser; the answer is what the user chose there, each `Picked { handle, name, path, size }`. A chosen FOLDER comes as the plain files beneath it, `path` being the folder's name and the names down to the file (`site/css/main.css`). Nothing chosen: an empty list |
| `file_info(handle) -> Picked`                                             | the same record again                                                                                                                                                                                                                                                                    |
| `read_file(handle, offset, length) -> bytes`                              | at most 4 MiB a call (`host::MAX_READ`), fewer where the file ends. A plugin reads in pieces and keeps none: a file may be gigabytes                                                                                                                                                     |
| `save_file(suggested_name) -> Picked?`                                    | the host asks the user where a file is to be kept; none: nowhere. Of the app's proposal only a name is taken                                                                                                                                                                             |
| `write_file(handle, offset, bytes)`, `finish_file(handle)`                | the file's bytes, in pieces; until `finish_file` they are beside the place under a name that says it is a part (`.<name>.part`), then the file takes its name and the handle is over                                                                                                     |

**The rule, which every host keeps** (in `clpsi`: `rust/clpsi/src/files.rs`, `Grants`):

1. **An app never names a file.** No service takes a path, and no answer contains one: a
   plugin knows a name, a place beneath what was chosen, a size and a number. There is no
   starting directory an app can say either: the chooser opens where the user is (the
   terminal's current directory, then wherever they last chose).
2. **A handle is good for exactly what the user chose**, for the app whose plugin was given
   it, while the host's session lasts. Any other number is refused in the same words
   ("that is not a file you chose for this app"), whether it was never given or was given to
   another app. Nothing is kept across sessions.
3. **A chosen folder is the plain files that were beneath it when it was chosen.** Links are
   not followed (a link out of the folder brings nothing in); names that begin with `.` are
   left out unless the user had the chooser show them; a file that was replaced by a link
   afterwards is not read. At most 65,536 files, 32 folders deep.
4. **What was chosen to be read is not written, and the reverse.**
5. **The chooser is the host's own screen**, as signing in is: no view draws it, and it is
   shown in the host's colour with the name of the app that asked. It is shown only for a
   request that the app's OWN view started, at the terminal whose view asked (as a question
   is): a plugin acting of its own accord, or serving another app's request, is refused, and
   no chooser comes up under another app's page. Where nobody is at a screen the refusal is
   the host's own (`needs-user: no-terminal`), never an empty choice.
6. **Naming a file on the host's own command line is choosing it.** `clpsi <app> <command>
<file>…` (below) takes each named file or folder as chosen by the user, and they are what
   the plugin's next `pick_files` answers, once; `-o <file>` likewise answers its next
   `save_file`. The plugin sees handles, as ever.

_The terminal's chooser_ (`files.rs`, `Picker`): one directory at a time, folders first, with
sizes; ↑ ↓ PageUp PageDown Home End move, → or Enter opens a folder, ← goes up; what is typed
filters the list, or, once it has a `/` or begins with `~`, is a path that Tab completes as
far as the names agree and Enter goes to (a folder) or takes (a file); Space marks (several,
across folders; a folder is marked whole, and the first row of a chooser that takes folders
is "this folder, whole"); Enter takes what is marked, or the file the arrow is on; Ctrl-T
shows the names that begin with `.`; Esc clears what is typed, then leaves with nothing
chosen. Keeping a file is the same screen with a name to type; a file that is there is
replaced only after Enter was pressed a second time.

_In a browser_ the same six services are answered by the browser's own chooser: the file
input and a drop (`pick_files`; the browser's `File` objects stay with the page that showed
the chooser and are read with `slice`), and a download (`save_file`). **Built for the
network's terminal page** ([terminal in a page](pages.md#the-terminal-in-a-page-clinetwork)), which is the one page
that is the client's own: the supervisor's host asks that page, the page shows ITS OWN
question first, in the client's colour and naming the app, and opens the browser's chooser
on the user's Enter (a browser shows one only inside the user's own key press); files
dropped onto the terminal while that question is open are what was chosen. A handle is the
host's own number, good for the app it was given to while that page is open; another number
and another app's are refused in the same words (`host/host.ts`, FILES;
`host/shell.test.ts`). **Not built for an app's own page:** there the host still answers "no
such method", and a
web page hands its plugin a file's bytes itself (the ipfs plugin's `upload_hash` /
`upload_send` take them from the page), which works because a page CAN read a file the user
gave it. That path stays; the one to move to is the plugin pulling from the host, because
then a terminal view, a page and a script use the same plugin methods, the view is not in
the path of the bytes, and the rule above is the host's on every client. A host without
these services answers "no such method", and a plugin says so in words.

(`term.file(path)`, a VIEW's request for the bytes of a file whose path the user typed into
the view, is older and is not this: the view names the path. It is bounded to 512 KiB of a
plain file and is used by the wallet's icon form and the contacts' import. It should be
replaced by a plugin's `pick_files`; until then, in `clpsi`, a view is trusted with what its
user types into it. The network's terminal page does not read a path at all: there the same
request brings up the client's question and the browser's chooser, and the view is given the
bytes of what the user chose, whatever was typed.)

## An app's commands

A convention (`psibase_client_plugin::command`), like `card`: a client plugin may have
methods `cmd_<word>(...) -> Progress { lines, done }`, made to be asked in one line by a
person or a script, with nothing drawn. `clpsi <app> <word> …` is such a line:

- a REQUIRED parameter of the method is the next word of the line; an OPTIONAL one is an
  option by its name (`--to @me/docs`, `--to=@me/docs`);
- **the words left over are files or folders of the device, named by the user**: the host
  takes each as chosen (rule 6 above). The user's own shell completes them (Tab) and expands
  them (`*.png`, `~/site`); clpsi does neither;
- `-o <file>` is where a file the command keeps goes; `--yes` approves its transactions; `--`
  ends the options;
- the lines are printed as they come. A command that takes long does a part of its work in
  each call and answers `done: false`; the host asks `cmd_next()` until it is done. No call
  waits longer than a request may, and nothing is polled;
- a failure is the call's failure, in the plugin's words, and the process's exit status.

`cmd_help` is the app's own word on its commands; a word that is no command lists them.
`clpsi call <app> <method> [json]` is unchanged and names no file.

See [open work](work.md#engineering-tasks) for the proposal to derive commands from the schema.
