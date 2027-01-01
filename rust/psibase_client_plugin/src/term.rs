//! A terminal view's side of the screen.
//!
//! A view is a module like its plugin: keys, mouse, resizes and its plugin's
//! events come in; frames for its part of the screen and requests to its
//! plugin go out. The client owns the terminal: it puts the frame on the
//! screen inside its own border, and draws every question itself.
//!
//! The interface is low level, a grid of cells; a view brings its widgets.
//! With the feature `view`, [`Screen`] is a `ratatui` terminal whose back
//! end draws into a [`Frame`] and sends it.

use crate::call::Notify;
use crate::envelope::HOST;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// A colour of a cell, as one number: 0 the terminal's default; 1 to 16 the
/// named colours (black, red, green, yellow, blue, magenta, cyan, gray,
/// dark gray, light red, light green, light yellow, light blue, light
/// magenta, light cyan, white); `0x0100_00NN` colour NN of the 256;
/// `0x02RR_GGBB` true colour.
///
/// One band of hues (caution orange) is the client's own: a cell a view
/// draws in it is moved to the nearest colour outside it.
pub type Color = u32;

pub const COLOR_DEFAULT: Color = 0;
pub const fn indexed(n: u8) -> Color {
    0x0100_0000 | n as u32
}
pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    0x0200_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

pub mod style {
    pub const BOLD: u16 = 1;
    pub const DIM: u16 = 2;
    pub const ITALIC: u16 = 4;
    pub const UNDERLINE: u16 = 8;
    pub const REVERSE: u16 = 16;
}

/// Text in one style starting at one cell. It stays on its row.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Run {
    pub x: u16,
    pub y: u16,
    pub text: String,
    pub fg: Color,
    pub bg: Color,
    pub style: u16,
}

/// What a view's region shows: everything, each time (cells no run covers
/// are blank).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Frame {
    pub cols: u16,
    pub rows: u16,
    pub runs: Vec<Run>,
    /// Where the text cursor is shown, if it is.
    pub cursor: Option<(u16, u16)>,
    /// What of this frame can be pointed at: see [`Hit`]. A trailing
    /// optional member, added after the first frames were in use: a
    /// client that does not know it reads the frame without it, and a
    /// frame without it reads here as none (see `CONTRACT` in the crate's
    /// root for the rule).
    pub hits: Option<Vec<Hit>>,
}

/// A part of what a view drew that can be pointed at (clicked, tapped),
/// and the key it stands for. The client that shows the frame turns a
/// press inside the region into the SAME message that key would send
/// (`key`), so a view has one path for what the user asks, whatever they
/// asked it with, and a client with no keyboard (a window, a page) can
/// drive a view that was written for keys. `key` is a key's `code`: a
/// character or a name ("1", "a", "Enter"), or a word of the view's own
/// that no keyboard sends ("row:7"), which its `key` handler understands.
/// Where regions overlap, the last one declared is on top. A press
/// outside every region reaches the view as a `mouse` message, as before.
/// The client's own frame around the view is the client's: no region of
/// a view reaches it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Hit {
    pub x: u16,
    pub y: u16,
    pub cols: u16,
    pub rows: u16,
    pub key: String,
}

impl Frame {
    /// The key of the region at a cell of the view's region, if one is there.
    pub fn hit_at(&self, x: u16, y: u16) -> Option<&str> {
        self.hits
            .iter()
            .flatten()
            .rev()
            .find(|h| {
                x >= h.x
                    && x < h.x.saturating_add(h.cols)
                    && y >= h.y
                    && y < h.y.saturating_add(h.rows)
            })
            .map(|h| h.key.as_str())
    }
}

/// A key. `code` is the character typed ("a", "A", ":", " ") or a name:
/// Enter, Esc, Tab, BackTab, Backspace, Delete, Up, Down, Left, Right, Home,
/// End, PageUp, PageDown, F1 to F12.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Key {
    pub code: String,
    pub ctrl: bool,
    pub alt: bool,
}

/// The mouse, in cells of the view's region. `kind`: down, up, drag,
/// scroll-up, scroll-down.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Mouse {
    pub kind: String,
    pub x: u16,
    pub y: u16,
}

pub mod view {
    use super::*;
    crate::interface! {
        /// What the client tells a view.
        pub trait Api = "view" {
            /// The size of the view's region: first once, then at every change.
            fn resize(cols: u16, rows: u16);
            fn key(key: Key);
            fn mouse(mouse: Mouse);
            /// The view was brought to the front because its own plugin
            /// asked (`host::present`): show `route` for the request
            /// `request` (ask the plugin what it is). Who asked is in the
            /// client's frame, and in what the plugin recorded.
            fn present(route: String, request: String);
        }
    }

    crate::interface! {
        /// What the client tells the view of an app that OWNS a stored
        /// action, to have it shown under another app's view (see
        /// [`crate::host::show`]): one more method of the view contract,
        /// declared apart so that a view which shows nothing is not
        /// changed. Such a view answers "no such method", and the client
        /// says in its own words that the app does not say.
        ///
        /// A view that shows takes it in its `dispatch` before
        /// `view::api_dispatch`: `"show" => view::show_dispatch(..)`.
        pub trait Show = "view" {
            /// Show the stored action this call is for in a region of
            /// this size: ask the app's own plugin, which reads it with
            /// [`crate::host::shown`], and draw what it answers. The
            /// view's frame is what the client puts under the asking
            /// view.
            fn show(cols: u16, rows: u16);
        }
    }
}

/// What the client says to a view that asked to be woken
/// ([`screen::Api::wake`]): a message from the host with this method and
/// no arguments. A view that uses the timer takes it in its `dispatch`,
/// before `view::api_dispatch` (which a view without one need not change).
pub const TICK: &str = "tick";
/// The soonest and the latest a view is woken, whatever it asks for.
pub const WAKE_SOONEST_MS: u32 = 50;
pub const WAKE_LATEST_MS: u32 = 60_000;

/// A LIST WHOSE ROWS ARE NUMBERED, however many there are: what a typed
/// digit means, and where the list is scrolled to. One rule for every
/// screen that numbers rows (the landing page's view, psicl's own home).
pub mod numbered {
    /// How long a number that a longer one begins with waits for its next
    /// digit before it is taken as it is (Enter takes it at once).
    pub const WAIT_MS: u32 = 900;

    /// What a key means for the list.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Meant {
        /// Open this row (its place in the list, from 0) now.
        Open(usize),
        /// This row's number was typed, and a longer number begins the
        /// same way: it is selected, and opened after [`WAIT_MS`] with
        /// nothing typed, or at Enter.
        Wait(usize),
        Nothing,
    }

    /// The digit `d` typed after the digits in `typed`, in a list of
    /// `count` rows. A number no longer one begins with opens at once
    /// ("2" of eleven; any digit of nine rows or fewer); one that a longer
    /// one begins with waits ("1" of eleven: 10 and 11 begin so).
    fn digit(typed: &mut String, d: char, count: usize) -> Meant {
        let number = |text: &str| {
            text.parse::<usize>()
                .ok()
                .filter(|n| *n >= 1 && *n <= count)
        };
        let both = format!("{typed}{d}");
        // Not a row's number after what was typed: the digit begins a new one.
        let text = match number(&both) {
            Some(_) => both,
            None => d.to_string(),
        };
        typed.clear();
        match number(&text) {
            Some(n) if n * 10 > count => Meant::Open(n - 1),
            Some(n) => {
                *typed = text;
                Meant::Wait(n - 1)
            }
            None => Meant::Nothing,
        }
    }

    /// What the key `code` means: a digit; or `row:<place>`, the word a
    /// row's region stands for (a press anywhere on the row). Any other
    /// key ends what was typed of a number.
    pub fn meant(typed: &mut String, code: &str, count: usize) -> Meant {
        if let Some(place) = code.strip_prefix("row:") {
            typed.clear();
            return match place.parse::<usize>() {
                Ok(i) if i < count => Meant::Open(i),
                _ => Meant::Nothing,
            };
        }
        let mut chars = code.chars();
        match (chars.next(), chars.next()) {
            (Some(d), None) if d.is_ascii_digit() => digit(typed, d, count),
            _ => {
                typed.clear();
                Meant::Nothing
            }
        }
    }

    /// What the screen says while a number waits: `typed` was typed, and
    /// it is the number of the row called `name`.
    pub fn waiting(typed: &str, name: &str, count: usize) -> String {
        format!("{typed}: Enter opens {name}; or type the next digit (up to {count}).")
    }

    /// The first line shown of a list of `total` lines in `height` lines,
    /// so that the lines `start..start + len` (the selected row) are
    /// shown: `offset` if they are already, else moved by as little as
    /// shows them. A row longer than the room shows from its first line.
    pub fn scrolled(offset: usize, start: usize, len: usize, total: usize, height: usize) -> usize {
        let offset = offset.min(total.saturating_sub(height));
        if start < offset {
            start
        } else if start + len > offset + height {
            (start + len).saturating_sub(height).min(start)
        } else {
            offset
        }
    }

    /// What a heading says of a list that is not shown whole: which rows
    /// are (from 0), and whether there are more lines above and below.
    pub fn shown(first: usize, last: usize, count: usize, above: bool, below: bool) -> String {
        let mut note = format!("{} to {} of {}", first + 1, last + 1, count);
        if above {
            note.push_str("   ↑ more above");
        }
        if below {
            note.push_str("   ↓ more below");
        }
        note
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn type_all(keys: &str, count: usize) -> Vec<Meant> {
            let mut typed = String::new();
            keys.chars()
                .map(|d| meant(&mut typed, &d.to_string(), count))
                .collect()
        }

        #[test]
        fn every_row_of_eleven_is_opened_by_its_number() {
            // Nine rows or fewer: a digit opens at once, as it always did.
            assert_eq!(type_all("1", 9), [Meant::Open(0)]);
            assert_eq!(type_all("9", 9), [Meant::Open(8)]);
            // Eleven: 1 could become 10 or 11, so it waits; the second digit opens.
            assert_eq!(type_all("10", 11), [Meant::Wait(0), Meant::Open(9)]);
            assert_eq!(type_all("11", 11), [Meant::Wait(0), Meant::Open(10)]);
            // 2 to 9 begin no longer number: at once.
            for n in 2..=9 {
                assert_eq!(type_all(&n.to_string(), 11), [Meant::Open(n - 1)]);
            }
            // 12 is no row of eleven: the 2 is a number of its own.
            assert_eq!(type_all("12", 11), [Meant::Wait(0), Meant::Open(1)]);
            // 0 alone, and a number past the last, are nothing.
            assert_eq!(type_all("0", 11), [Meant::Nothing]);
            assert_eq!(type_all("5", 4), [Meant::Nothing]);
            // A key that is not a digit ends what was typed.
            let mut typed = String::new();
            assert_eq!(meant(&mut typed, "1", 11), Meant::Wait(0));
            assert_eq!(typed, "1");
            assert_eq!(meant(&mut typed, "Down", 11), Meant::Nothing);
            assert_eq!(typed, "");
            assert_eq!(meant(&mut typed, "0", 11), Meant::Nothing);
            // Every row of 25 is reached by typing its number.
            for n in 1..=25usize {
                let last = type_all(&n.to_string(), 25).pop();
                assert!(
                    matches!(last, Some(Meant::Open(i)) | Some(Meant::Wait(i)) if i == n - 1),
                    "{n}: {last:?}"
                );
            }
            // A press on a row is that row, whatever was typed.
            let mut typed = "1".to_string();
            assert_eq!(meant(&mut typed, "row:10", 11), Meant::Open(10));
            assert_eq!(typed, "");
            assert_eq!(meant(&mut typed, "row:11", 11), Meant::Nothing);
        }

        #[test]
        fn a_list_is_scrolled_by_as_little_as_shows_the_selected_row() {
            // Shown already: not moved.
            assert_eq!(scrolled(2, 4, 1, 20, 5), 2);
            // Below the window: its last line is the window's last.
            assert_eq!(scrolled(2, 9, 2, 20, 5), 6);
            // Above: its first line is the window's first.
            assert_eq!(scrolled(6, 3, 2, 20, 5), 3);
            // A row longer than the room: from its first line.
            assert_eq!(scrolled(0, 8, 7, 20, 5), 8);
            // A list that got shorter, or a window that got taller.
            assert_eq!(scrolled(15, 3, 1, 6, 5), 1);
            assert_eq!(scrolled(4, 0, 1, 3, 5), 0);
        }
    }
}

pub mod screen {
    use super::*;
    crate::interface! {
        /// What a view tells the client. All are notifications.
        pub trait Api = "term" {
            /// The view's region, whole.
            fn frame(frame: Frame);
            /// A line for the client's status bar: the keys that do something here.
            fn hint(text: String);
            /// The view is done; the client leaves it.
            fn quit();
            /// WAKE ME: the client says [`TICK`] to this view once, about
            /// `ms` milliseconds from now. A view has no clock and may not
            /// wait in a call; this is its one timer (how long a typed
            /// "1" waits for a second digit, say). 0 takes it back.
            ///
            /// What a client holds a view to: ONE pending wake for a view
            /// (the next replaces it); the user's next key to the view
            /// takes it back, so a tick never arrives after a key it was
            /// set before; never sooner than [`WAKE_SOONEST_MS`] and never
            /// later than [`WAKE_LATEST_MS`]. A view that asks again at
            /// every tick is therefore told at most twenty times a second
            /// and costs one sleeping timer: it cannot spin the terminal.
            fn wake(ms: u32);

            // ---- requests: use [`ask_client`] ----
            /// The bytes of a file the user named (a path as they typed
            /// it): how a terminal view gets an image or a document, since
            /// a view has no file system. At most [`MAX_FILE`] bytes; the
            /// client refuses more, and anything that is not a plain file.
            fn file(path: String) -> Vec<u8>;
            /// Who is signed in, where, and who else could be.
            fn identity() -> Identity;
            /// Starts the client's own sign-in as `account` (one of
            /// `Identity::accounts`). One user per broker: the client ends
            /// this session and starts another, with new instances of every
            /// plugin and view. Nothing comes back to this instance.
            fn switch_to(account: String);
            /// Signs out: as `switch_to`, to nobody.
            fn sign_out();
            /// The apps this client can open (those with a view for it),
            /// and which are open now. For the landing page.
            fn apps() -> Vec<AppEntry>;
            /// Brings an app's view to the front (starting it if need be).
            /// What is in front stays live behind it.
            ///
            /// WHO IS HEARD, for this call and for `sign_in`: the client
            /// acts only for the view the person is in, and only as what
            /// follows a key the person gave that view (a press on a
            /// region the view declared is that key; a [`TICK`] the view
            /// asked for at that key still follows it, until the person
            /// does anything else). Not heard: a view that is not in
            /// front; a view under a screen of the client's own (its
            /// sign-in screen, a question it asks the person); a view
            /// that asks of itself, at its start, on a clock or in a
            /// loop. And a view brought up for another app's decision is
            /// never the view in front for these calls, whatever key it
            /// is given. What a view asks while it is not heard is
            /// DROPPED, not kept for later. The view is told nothing
            /// either way: the answer is the same whether the client
            /// acted or not.
            ///
            /// So `open` with no key of the person's is dropped. (A
            /// browser's dock asks the person, on its own bar, before an
            /// open by code. A terminal client has no such question yet:
            /// that is left.)
            fn open(app: String);
            /// The client's own sign-in screen: signing in is the
            /// client's, never a view's (a view cannot draw it, and never
            /// sees a key or a passphrase). `then`: an app to open once
            /// signed in, or empty. On success the session ends and
            /// another begins, as with `switch_to`.
            ///
            /// Heard as `open` is, and from no other view. It is ONE
            /// screen however often it is asked for: while it is shown
            /// another ask changes nothing (what the person typed there
            /// stays), and once the person has left it only a key of
            /// theirs brings another. The view learns nothing by it: not
            /// that the screen came up, not what was typed there, not
            /// that it was left.
            fn sign_in(then: String);
            /// A TRANSFER SENT TO ANOTHER NETWORK IS FINISHED THERE, by the
            /// client itself (gofractally/psibase#2449): the bridge's view
            /// asks after its plugin's `send_to` succeeded. `network`: the
            /// other network's address, as the person typed it after the
            /// `@` (`closed.localhost:8843`); `seq` and `body`: the
            /// transfer's number and its body (base64url, as its link
            /// carries it). The client receives it on that network AS THE
            /// PERSON'S ACCOUNT THERE, where this client is signed in
            /// there and the person has said yes to it (the client's own
            /// question, once for a network); a view gains no call on
            /// another network by this. The answer is what happened, in
            /// words for the person. Only the app `bridge`'s view is
            /// answered. It may take a minute.
            fn carry(network: String, seq: u64, body: String) -> Carried;
        }
    }
}

/// What became of [`screen::Api::carry`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Carried {
    /// It was received on the other network.
    pub arrived: bool,
    /// What happened, for the person: "Arrived on closed.localhost:8843.",
    /// or why not and what finishes it.
    pub text: String,
}

/// An app the client can open.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AppEntry {
    pub name: String,
    /// Its view was started in this session: it is live in the background.
    pub open: bool,
}

/// The most bytes of a file a view may be given.
pub const MAX_FILE: usize = 512 * 1024;

/// Who is signed in at this client, as a view may know it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Identity {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// The network: the node's host.
    pub network: String,
    /// The accounts this client could sign in as (it holds their keys).
    pub accounts: Vec<String>,
}

/// The client's screen, for a view: `term::client().frame(frame)`.
pub fn client() -> screen::api::Proxy<Notify> {
    screen::api::Proxy(Notify::new(HOST))
}

/// The client's services that answer: `term::ask_client().file(path).await`.
pub fn ask_client() -> screen::api::Proxy<crate::call::Remote> {
    screen::api::Proxy(crate::call::Remote::new(HOST))
}

#[cfg(feature = "view")]
pub use ratatui_backend::{hit, FrameBackend, Screen};

#[cfg(feature = "view")]
mod ratatui_backend {
    use super::*;
    use ratatui::backend::{Backend, ClearType, WindowSize};
    use ratatui::buffer::{Buffer, Cell};
    use ratatui::layout::{Position, Rect, Size};
    use ratatui::style::{Color as RColor, Modifier};
    use std::io;

    fn color(c: RColor) -> Color {
        match c {
            RColor::Reset => COLOR_DEFAULT,
            RColor::Black => 1,
            RColor::Red => 2,
            RColor::Green => 3,
            RColor::Yellow => 4,
            RColor::Blue => 5,
            RColor::Magenta => 6,
            RColor::Cyan => 7,
            RColor::Gray => 8,
            RColor::DarkGray => 9,
            RColor::LightRed => 10,
            RColor::LightGreen => 11,
            RColor::LightYellow => 12,
            RColor::LightBlue => 13,
            RColor::LightMagenta => 14,
            RColor::LightCyan => 15,
            RColor::White => 16,
            RColor::Indexed(n) => indexed(n),
            RColor::Rgb(r, g, b) => rgb(r, g, b),
        }
    }

    fn modifiers(m: Modifier) -> u16 {
        let mut bits = 0;
        for (modifier, bit) in [
            (Modifier::BOLD, style::BOLD),
            (Modifier::DIM, style::DIM),
            (Modifier::ITALIC, style::ITALIC),
            (Modifier::UNDERLINED, style::UNDERLINE),
            (Modifier::REVERSED, style::REVERSE),
        ] {
            if m.contains(modifier) {
                bits |= bit;
            }
        }
        bits
    }

    /// The frame a buffer shows: runs of cells in one style, blanks in the
    /// default style left out.
    pub fn frame_of(buffer: &Buffer, cursor: Option<(u16, u16)>) -> Frame {
        let area = buffer.area;
        let mut runs: Vec<Run> = Vec::new();
        for y in 0..area.height {
            let mut open: Option<Run> = None;
            let mut next_x = 0u16;
            for x in 0..area.width {
                let cell = &buffer[(area.x + x, area.y + y)];
                let symbol = cell.symbol();
                let (fg, bg, st) = (color(cell.fg), color(cell.bg), modifiers(cell.modifier));
                let blank = (symbol == " " || symbol.is_empty())
                    && bg == 0
                    && st & (style::REVERSE | style::UNDERLINE) == 0;
                if blank {
                    if let Some(run) = open.take() {
                        runs.push(run);
                    }
                    continue;
                }
                match &mut open {
                    Some(run) if run.fg == fg && run.bg == bg && run.style == st && next_x == x => {
                        run.text.push_str(symbol);
                    }
                    _ => {
                        if let Some(run) = open.take() {
                            runs.push(run);
                        }
                        open = Some(Run {
                            x,
                            y,
                            text: symbol.to_string(),
                            fg,
                            bg,
                            style: st,
                        });
                    }
                }
                next_x = x + 1;
            }
            if let Some(run) = open.take() {
                runs.push(run);
            }
        }
        Frame {
            cols: area.width,
            rows: area.height,
            runs,
            cursor,
            hits: None,
        }
    }

    /// A ratatui back end that draws into a buffer and, when flushed, sends
    /// it to the client as a frame.
    pub struct FrameBackend {
        buffer: Buffer,
        cursor: Position,
        cursor_shown: bool,
    }

    impl FrameBackend {
        pub fn new(cols: u16, rows: u16) -> FrameBackend {
            FrameBackend {
                buffer: Buffer::empty(Rect::new(0, 0, cols, rows)),
                cursor: Position::new(0, 0),
                cursor_shown: false,
            }
        }
        pub fn resize(&mut self, cols: u16, rows: u16) {
            self.buffer = Buffer::empty(Rect::new(0, 0, cols, rows));
        }
        pub fn frame(&self) -> Frame {
            let mut frame = frame_of(
                &self.buffer,
                self.cursor_shown.then_some((self.cursor.x, self.cursor.y)),
            );
            frame.hits =
                HITS.with(|hits| Some(hits.borrow().clone()).filter(|hits| !hits.is_empty()));
            frame
        }
    }

    impl Backend for FrameBackend {
        fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
        where
            I: Iterator<Item = (u16, u16, &'a Cell)>,
        {
            let area = self.buffer.area;
            for (x, y, cell) in content {
                if x < area.width && y < area.height {
                    self.buffer[(x, y)] = cell.clone();
                }
            }
            Ok(())
        }
        fn hide_cursor(&mut self) -> io::Result<()> {
            self.cursor_shown = false;
            Ok(())
        }
        fn show_cursor(&mut self) -> io::Result<()> {
            self.cursor_shown = true;
            Ok(())
        }
        fn get_cursor_position(&mut self) -> io::Result<Position> {
            Ok(self.cursor)
        }
        fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
            self.cursor = position.into();
            Ok(())
        }
        fn clear(&mut self) -> io::Result<()> {
            self.buffer.reset();
            Ok(())
        }
        fn clear_region(&mut self, _clear_type: ClearType) -> io::Result<()> {
            self.buffer.reset();
            Ok(())
        }
        fn size(&self) -> io::Result<Size> {
            Ok(Size::new(self.buffer.area.width, self.buffer.area.height))
        }
        fn window_size(&mut self) -> io::Result<WindowSize> {
            let size = Size::new(self.buffer.area.width, self.buffer.area.height);
            Ok(WindowSize {
                columns_rows: size,
                pixels: Size::new(0, 0),
            })
        }
        fn flush(&mut self) -> io::Result<()> {
            client().frame(self.frame());
            Ok(())
        }
    }

    thread_local! {
        /// The regions declared while the frame that is being drawn was drawn.
        static HITS: std::cell::RefCell<Vec<Hit>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// Declares, while drawing, that `area` of what is drawn stands for the
    /// key `key`: a press there is that key. See [`Hit`].
    pub fn hit(area: Rect, key: impl Into<String>) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        HITS.with(|hits| {
            hits.borrow_mut().push(Hit {
                x: area.x,
                y: area.y,
                cols: area.width,
                rows: area.height,
                key: key.into(),
            })
        });
    }

    /// A view's screen: a ratatui terminal on the client's region.
    pub struct Screen {
        terminal: ratatui::Terminal<FrameBackend>,
    }

    impl Screen {
        pub fn new(cols: u16, rows: u16) -> Screen {
            Screen {
                terminal: ratatui::Terminal::new(FrameBackend::new(cols, rows)).expect("a buffer"),
            }
        }
        pub fn resize(&mut self, cols: u16, rows: u16) {
            self.terminal.backend_mut().resize(cols, rows);
            let _ = self.terminal.resize(Rect::new(0, 0, cols, rows));
        }
        pub fn size(&self) -> (u16, u16) {
            let size = self.terminal.backend().size().unwrap_or_default();
            (size.width, size.height)
        }
        /// Draws and sends the frame.
        pub fn draw(&mut self, render: impl FnOnce(&mut ratatui::Frame)) {
            // The regions are of this frame: what an earlier one declared is gone.
            HITS.with(|hits| hits.borrow_mut().clear());
            let _ = self.terminal.draw(render);
        }
    }
}
