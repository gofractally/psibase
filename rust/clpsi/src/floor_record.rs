//! THE SESSION'S FLOOR, KEPT ACROSS THE END OF A COMMAND
//! (gofractally/psibase#2425; the browser host's `floor-record.ts` is the
//! same thing for a page that is loaded again).
//!
//! A transaction's receipt names the block the transaction is IN while the
//! node's head is still the block before. A driver keeps that block as its
//! floor and reads nothing below it, but the floor is in the driver's
//! memory, and `clpsi <app> <command>` and `clpsi call` each run a driver
//! of their own: `clpsi ipfs upload …` followed at once by `clpsi ipfs ls`
//! was answered as of the block before the upload (seen on a live node:
//! the folder just uploaded was "not there").
//!
//! So a command whose transaction was applied writes down the block and
//! the time, in the user's directory for the network, and a driver made
//! soon after starts with it as its floor (the higher of it and
//! `--at-least-block`).
//!
//! WHAT IS WRITTEN: `<block> <time in milliseconds>`. Not a credential and
//! nothing of what was sent.
//!
//! AN OLD RECORD IS NEVER TAKEN. The node's head passes the receipt's
//! block within about a block's time; past `FLOOR_STATED_MS` the record is
//! as if absent, as is anything that is not two whole numbers or names a
//! time in the future. A miss is one stale read, never a grant.
use std::path::{Path, PathBuf};

/// For how long after a receipt a new driver takes its block.
pub const FLOOR_STATED_MS: u64 = 10_000;

/// The record's file in a user's directory for a network.
pub fn file(user_dir: &Path) -> PathBuf {
    user_dir.join("floor")
}

/// The block of a record's text, if it is well formed and was written
/// less than `FLOOR_STATED_MS` before `now`; otherwise 0.
fn fresh(text: &str, now: u64) -> u32 {
    let mut words = text.split_ascii_whitespace();
    let (Some(block), Some(at), None) = (words.next(), words.next(), words.next()) else {
        return 0;
    };
    let (Ok(block), Ok(at)) = (block.parse::<u32>(), at.parse::<u64>()) else {
        return 0;
    };
    if at > now || now - at >= FLOOR_STATED_MS {
        return 0;
    }
    block
}

/// The floor a driver starts with: the block written down a moment ago, or 0.
pub fn stated(file: &Path, now: u64) -> u32 {
    std::fs::read_to_string(file).map_or(0, |text| {
        if text.len() > 100 {
            0
        } else {
            fresh(&text, now)
        }
    })
}

/// Writes down the block a transaction was applied in. (Not being able to
/// is no failure of the command: the next one may read a block early.)
pub fn record(file: &Path, block: u32, now: u64) {
    if block != 0 {
        let _ = crate::config::write_private(file, format!("{block} {now}\n").as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_is_taken_for_ten_seconds_and_only_if_it_is_two_whole_numbers() {
        assert_eq!(fresh("58 1000\n", 1000), 58);
        assert_eq!(fresh("58 1000\n", 1000 + FLOOR_STATED_MS - 1), 58);
        assert_eq!(
            fresh("58 1000\n", 1000 + FLOOR_STATED_MS),
            0,
            "an old record is never taken"
        );
        assert_eq!(
            fresh("58 2000\n", 1000),
            0,
            "nor one of a time that has not come"
        );
        for text in [
            "",
            "58",
            "58 1000 7",
            "-1 1000",
            "4294967296 1000",
            "x 1000",
            "58 y",
        ] {
            assert_eq!(fresh(text, 1000), 0, "{text}");
        }
    }

    #[test]
    fn what_a_command_wrote_down_is_what_the_next_starts_with() {
        let dir = std::env::temp_dir().join(format!("clpsi-floor-{}", std::process::id()));
        let file = file(&dir);
        assert_eq!(stated(&file, 5000), 0, "no record: no floor");
        record(&file, 0, 5000);
        assert_eq!(stated(&file, 5000), 0, "no block: nothing is written");
        record(&file, 71, 5000);
        assert_eq!(stated(&file, 5001), 71);
        assert_eq!(stated(&file, 5000 + FLOOR_STATED_MS), 0);
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
