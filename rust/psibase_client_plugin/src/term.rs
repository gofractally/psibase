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
            fn open(app: String);
            /// The client's own sign-in screen: signing in is the
            /// client's, never a view's (a view cannot draw it, and never
            /// sees a key or a passphrase). `then`: an app to open once
            /// signed in, or empty. On success the session ends and
            /// another begins, as with `switch_to`.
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
