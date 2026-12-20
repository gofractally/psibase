//! WHEN THIS DEVICE FIRST SAW EACH LETTER (`api::FirstSeen`), and the time
//! a letter is ORDERED by: the earlier of what its writer said and when it
//! was first seen here. The reasons are with the table's type.

use crate::api::{FirstSeen, Message, Seen};
use crate::letters;
use psibase_client_plugin::{now_ms, Error, Result, Table};

/// A folder of the account's.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    Inbox,
    Sent,
}

fn list(row: &mut FirstSeen, folder: Folder) -> &mut Vec<Seen> {
    match folder {
        Folder::Inbox => &mut row.inbox,
        Folder::Sent => &mut row.sent,
    }
}

/// The row's key: the text of the account's NUMBER, whichever way `user` writes the account.
/// The key of an account's rows on the device: the text of its NUMBER,
/// whichever way the host writes the account.
pub fn key(user: &str) -> Result<String> {
    letters::account(user)
        .map(|number| number.text())
        .ok_or_else(|| Error::new("not an account"))
}

/// The other account of a letter, as it is written down: its number (0 for what is no account's text).
fn who(text: &str) -> u64 {
    letters::account(text).map_or(0, |number| number.value)
}

/// WHAT IS WRITTEN DOWN AFTER A READ that found `found` (the other account
/// and the id of each letter), at `now`: each letter once, in the order
/// found; one that was written down keeps its time, a new one is seen now,
/// and one that is not found is left out.
pub fn noted(held: &[Seen], found: &[(u64, Vec<u8>)], now: u64) -> Vec<Seen> {
    let mut out: Vec<Seen> = Vec::with_capacity(found.len());
    for (who, id) in found {
        if out.iter().any(|seen| seen.who == *who && seen.id == *id) {
            continue;
        }
        let ms = held
            .iter()
            .find(|seen| seen.who == *who && seen.id == *id)
            .map_or(now, |seen| seen.ms);
        out.push(Seen {
            who: *who,
            id: id.clone(),
            ms,
        });
    }
    out
}

async fn row(key: &str) -> Result<FirstSeen> {
    Ok(Table::<FirstSeen>::new()
        .get(&key.to_string())
        .await?
        .unwrap_or_else(|| FirstSeen {
            user: key.to_string(),
            ..FirstSeen::default()
        }))
}

/// A FOLDER OF `user` WAS READ and these letters are in it (`other`: who
/// wrote each, or who each is for): each is ordered by the earlier of its
/// writer's time and when this device first saw it, which is written down
/// where it was not (and only then: a read that finds nothing new writes
/// nothing).
pub async fn order(
    user: &str,
    folder: Folder,
    letters_: &mut [Message],
    other: fn(&Message) -> &str,
) -> Result<()> {
    let key = key(user)?;
    let mut row = row(&key).await?;
    let found: Vec<(u64, Vec<u8>)> = letters_
        .iter()
        .map(|letter| {
            (
                who(other(letter)),
                letters::unhex(&letter.id).unwrap_or_default(),
            )
        })
        .collect();
    let now = noted(list(&mut row, folder), &found, now_ms());
    for (letter, (who, id)) in letters_.iter_mut().zip(&found) {
        let seen = now
            .iter()
            .find(|seen| seen.who == *who && seen.id == *id)
            .map_or(letter.time_ms, |seen| seen.ms);
        letter.order_ms = letter.time_ms.min(seen);
    }
    if *list(&mut row, folder) != now {
        *list(&mut row, folder) = now;
        Table::<FirstSeen>::new().put(&row).await?;
    }
    Ok(())
}

/// `user` MADE THE LETTER `id` FOR `to` ON THIS DEVICE, at `ms` by its
/// clock: it is first seen then, whatever the clock says when the letters
/// sent are next read.
pub async fn made(user: &str, to: &str, id: &[u8], ms: u64) -> Result<()> {
    let key = key(user)?;
    let mut row = row(&key).await?;
    row.sent.push(Seen {
        who: who(to),
        id: id.to_vec(),
        ms,
    });
    Table::<FirstSeen>::new().put(&row).await
}
