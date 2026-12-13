//! Bars as characters: one column a bar, a wick (`│`) from its low to its
//! high and a body (`█`, `▒` while the bar is open) from its open to its
//! close, the volume as a row of eighths below. Geometry only: a figure
//! becomes a float here to find its row, and nothing drawn from a float
//! is ever a figure the user reads (the labels are the plugin's texts).

use exchange_client_api::Candle;

/// What one cell of the chart shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Empty,
    /// A bar's wick or body: `up` where it closed at or above its open.
    Wick {
        up: bool,
    },
    Body {
        up: bool,
        open: bool,
    },
    /// The time before this bar had no trades.
    Gap,
}

impl Cell {
    pub fn glyph(self) -> char {
        match self {
            Cell::Empty => ' ',
            Cell::Wick { .. } => '│',
            Cell::Body { open: false, .. } => '█',
            Cell::Body { open: true, .. } => '▒',
            Cell::Gap => '┊',
        }
    }
}

/// A chart of `cols` by `rows` cells: the latest bars, one a column, at
/// the right edge. `low` and `high` are the prices of the bottom and the
/// top row; `volume` is one cell a column, 0 (nothing) to 8 (the most).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chart {
    pub cells: Vec<Vec<Cell>>,
    pub volume: Vec<u8>,
    pub low: f64,
    pub high: f64,
    /// The column of the first bar shown, and how many are shown.
    pub first: usize,
    pub shown: usize,
}

fn figure(digits: &str, precision: u8) -> f64 {
    digits.parse::<f64>().unwrap_or(0.0) / 10f64.powi(precision as i32)
}

pub fn chart(bars: &[Candle], precision: u8, cols: usize, rows: usize) -> Chart {
    let mut chart = Chart {
        cells: vec![vec![Cell::Empty; cols]; rows],
        volume: vec![0; cols],
        ..Chart::default()
    };
    if cols == 0 || rows == 0 || bars.is_empty() {
        return chart;
    }
    let bars = &bars[bars.len().saturating_sub(cols)..];
    let price = |digits: &str| figure(digits, precision);
    let low = bars
        .iter()
        .map(|b| price(&b.low))
        .fold(f64::INFINITY, f64::min);
    let high = bars.iter().map(|b| price(&b.high)).fold(0.0, f64::max);
    // A little room above and below, and a range that is never nothing.
    let pad = ((high - low) * 0.06)
        .max(high * 0.00002)
        .max(f64::MIN_POSITIVE);
    let (low, high) = (low - pad, high + pad);
    let row_of = |p: f64| (((high - p) / (high - low) * rows as f64) as usize).min(rows - 1);
    let most = bars
        .iter()
        .map(|b| b.volume.parse::<f64>().unwrap_or(0.0))
        .fold(0.0, f64::max);
    let first = cols - bars.len();
    for (i, bar) in bars.iter().enumerate() {
        let column = first + i;
        let (open, close) = (price(&bar.open), price(&bar.close));
        let up = close >= open;
        if bar.gap {
            for row in chart.cells.iter_mut() {
                row[column] = Cell::Gap;
            }
        }
        for row in row_of(price(&bar.high))..=row_of(price(&bar.low)) {
            chart.cells[row][column] = Cell::Wick { up };
        }
        for row in row_of(open.max(close))..=row_of(open.min(close)) {
            chart.cells[row][column] = Cell::Body {
                up,
                open: !bar.complete,
            };
        }
        let volume = bar.volume.parse::<f64>().unwrap_or(0.0);
        chart.volume[column] = if most > 0.0 && volume > 0.0 {
            ((volume / most * 8.0).ceil() as u8).clamp(1, 8)
        } else {
            0
        };
    }
    chart.low = low;
    chart.high = high;
    chart.first = first;
    chart.shown = bars.len();
    chart
}

/// The volume cell: eighths of a block.
pub fn volume_glyph(eighths: u8) -> char {
    [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][eighths.min(8) as usize]
}

/// A price on the axis: enough digits to tell two rows apart, no more.
pub fn axis(price: f64, range: f64) -> String {
    let places = if range <= 0.0 {
        2
    } else {
        (2.0 - range.log10().floor()).clamp(0.0, 12.0) as usize
    };
    format!("{price:.places$}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(
        time: u64,
        open: u64,
        high: u64,
        low: u64,
        close: u64,
        volume: u64,
        complete: bool,
    ) -> Candle {
        Candle {
            time,
            open: open.to_string(),
            high: high.to_string(),
            low: low.to_string(),
            close: close.to_string(),
            volume: volume.to_string(),
            complete,
            ..Candle::default()
        }
    }

    fn picture(chart: &Chart) -> Vec<String> {
        chart
            .cells
            .iter()
            .map(|row| row.iter().map(|c| c.glyph()).collect())
            .collect()
    }

    #[test]
    fn a_bar_is_a_wick_and_a_body_in_its_column_at_the_right_edge() {
        // Two bars of prices 100..200 (no decimals), ten rows.
        let bars = [
            bar(60, 110, 200, 100, 190, 5, true),
            bar(120, 190, 195, 120, 130, 10, false),
        ];
        let c = chart(&bars, 0, 4, 10);
        assert_eq!((c.first, c.shown), (2, 2));
        let p = picture(&c);
        // Nothing left of the first bar.
        assert!(p.iter().all(|row| row.starts_with("  ")));
        // The first bar rose: body from 110 to 190, wick to 200 and 100.
        let first: String = p.iter().map(|row| row.chars().nth(2).unwrap()).collect();
        assert_eq!(first, "│████████│");
        // The second is open and fell: its body is drawn open.
        let second: String = p.iter().map(|row| row.chars().nth(3).unwrap()).collect();
        assert!(second.contains('▒') && !second.contains('█'));
        assert!(matches!(
            c.cells[5][2],
            Cell::Body {
                up: true,
                open: false
            }
        ));
        assert!(matches!(
            c.cells[5][3],
            Cell::Body {
                up: false,
                open: true
            }
        ));
        // The volume: the most is a whole block, half of it is half.
        assert_eq!((c.volume[2], c.volume[3]), (4, 8));
        assert_eq!(volume_glyph(c.volume[3]), '█');
        assert!(c.low < 100.0 && c.high > 200.0);
    }

    #[test]
    fn only_as_many_bars_as_there_are_columns_the_latest_ones() {
        let bars: Vec<Candle> = (0..10)
            .map(|i| bar(60 * i, 100 + i, 101 + i, 99 + i, 100 + i, 1, true))
            .collect();
        let c = chart(&bars, 0, 3, 5);
        assert_eq!((c.first, c.shown), (0, 3));
        // The latest three: prices 106..110.
        assert!(c.low > 105.0 && c.high < 111.0);
    }

    #[test]
    fn a_time_without_trades_is_marked_and_one_price_is_still_a_bar() {
        let mut late = bar(600, 100, 100, 100, 100, 0, true);
        late.gap = true;
        let c = chart(&[bar(60, 100, 100, 100, 100, 1, true), late], 0, 2, 3);
        // One price: a body of one row, and the gap's column is marked.
        assert_eq!(
            picture(&c)
                .iter()
                .filter(|row| row.starts_with('█'))
                .count(),
            1
        );
        assert_eq!(c.cells.iter().filter(|row| row[1] == Cell::Gap).count(), 2);
        assert_eq!(c.volume, [8, 0]);
        // Nothing to draw: an empty chart of the size asked for.
        let empty = chart(&[], 0, 2, 3);
        assert_eq!((empty.cells.len(), empty.shown), (3, 0));
        assert_eq!(chart(&[bar(60, 1, 1, 1, 1, 1, true)], 0, 0, 3).shown, 0);
    }

    #[test]
    fn an_axis_price_has_the_digits_its_range_needs() {
        assert_eq!(axis(65000.4, 900.0), "65000");
        assert_eq!(axis(1.2345, 0.5), "1.234");
        assert_eq!(axis(0.000123456, 0.00001), "0.0001235");
        assert_eq!(axis(5.0, 0.0), "5.00");
    }
}
