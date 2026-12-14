//! A composed grid as the escape sequences a terminal is written: what
//! `tui.rs`'s `paint` does through crossterm, written out (ECMA-48 / xterm).

use crate::screen::Grid;
use psibase_client_plugin::term;
use std::fmt::Write;

/// The SGR parameters of a colour, as foreground (`base` 30) or background (40).
fn colour(out: &mut String, color: term::Color, base: u32) {
    match color >> 24 {
        1 => write!(out, ";{};5;{}", base + 8, color as u8),
        2 => write!(
            out,
            ";{};2;{};{};{}",
            base + 8,
            (color >> 16) as u8,
            (color >> 8) as u8,
            color as u8
        ),
        _ => match color {
            // The eight colours, then their bright forms (+60).
            1..=8 => write!(out, ";{}", base + color - 1),
            9..=16 => write!(out, ";{}", base + 60 + color - 9),
            _ => write!(out, ";{}", base + 9),
        },
    }
    .expect("writing to a string");
}

/// What to write to the terminal so that it shows `grid`: the rows that
/// differ from `previous` (all of them where the size changed), and the
/// cursor.
pub fn paint(grid: &Grid, previous: Option<&Grid>) -> String {
    let mut out = String::new();
    let same_size = previous.map_or(false, |p| p.cols == grid.cols && p.rows == grid.rows);
    if !same_size {
        out.push_str("\x1b[0m\x1b[2J");
    }
    out.push_str("\x1b[?25l");
    for y in 0..grid.rows {
        let row = |g: &Grid| {
            g.cells[y as usize * g.cols as usize..(y as usize + 1) * g.cols as usize].to_vec()
        };
        if same_size && previous.map(row) == Some(row(grid)) {
            continue;
        }
        write!(out, "\x1b[{};1H", y + 1).expect("writing to a string");
        let mut current: Option<(u32, u32, u16)> = None;
        for x in 0..grid.cols {
            let cell = grid.at(x, y);
            if cell.ch == '\0' {
                continue;
            }
            if current != Some((cell.fg, cell.bg, cell.style)) {
                out.push_str("\x1b[0");
                colour(&mut out, cell.fg, 30);
                colour(&mut out, cell.bg, 40);
                for (bit, code) in [
                    (term::style::BOLD, 1),
                    (term::style::DIM, 2),
                    (term::style::ITALIC, 3),
                    (term::style::UNDERLINE, 4),
                    (term::style::REVERSE, 7),
                ] {
                    if cell.style & bit != 0 {
                        write!(out, ";{code}").expect("writing to a string");
                    }
                }
                out.push('m');
                current = Some((cell.fg, cell.bg, cell.style));
            }
            out.push(cell.ch);
        }
    }
    out.push_str("\x1b[0m");
    if let Some((x, y)) = grid.cursor {
        write!(out, "\x1b[{};{}H\x1b[?25h", y + 1, x + 1).expect("writing to a string");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Cell;

    #[test]
    fn only_the_rows_that_changed_are_written_and_every_colour_form_is_said() {
        let mut grid = Grid::new(4, 2);
        grid.put(
            0,
            0,
            Cell {
                ch: 'a',
                fg: 2,
                bg: 0,
                style: term::style::BOLD,
            },
        );
        grid.put(
            1,
            0,
            Cell {
                ch: 'b',
                fg: term::indexed(236),
                bg: term::rgb(255, 135, 0),
                style: 0,
            },
        );
        grid.put(
            2,
            0,
            Cell {
                ch: 'c',
                fg: 10,
                bg: 16,
                style: 0,
            },
        );
        let first = paint(&grid, None);
        assert!(
            first.starts_with("\x1b[0m\x1b[2J"),
            "a first screen clears: {first:?}"
        );
        assert!(
            first.contains("\x1b[1;1H\x1b[0;31;49;1ma"),
            "red, bold: {first:?}"
        );
        assert!(
            first.contains("\x1b[0;38;5;236;48;2;255;135;0mb"),
            "{first:?}"
        );
        assert!(
            first.contains("\x1b[0;91;107mc"),
            "the bright forms: {first:?}"
        );
        assert!(first.contains("\x1b[2;1H"));
        let mut next = grid.clone();
        next.put(
            0,
            1,
            Cell {
                ch: 'z',
                fg: 0,
                bg: 0,
                style: 0,
            },
        );
        next.cursor = Some((1, 1));
        let second = paint(&next, Some(&grid));
        assert!(
            !second.contains("\x1b[1;1H") && !second.contains("\x1b[2J"),
            "row 1 did not change: {second:?}"
        );
        assert!(second.contains("\x1b[2;1H\x1b[0;39;49mz"));
        assert!(
            second.ends_with("\x1b[2;2H\x1b[?25h"),
            "the cursor is shown where the grid says: {second:?}"
        );
    }
}
