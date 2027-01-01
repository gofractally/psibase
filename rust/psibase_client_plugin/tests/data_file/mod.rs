//! How a test holds a data file that every side reads (`tests/data/`) to
//! the text this crate makes now.

/// THE FILE IS READ AND COMPARED BEFORE ANYTHING IS WRITTEN. A file that
/// is the text passes and is not written, whatever the environment says.
/// One that differs fails; with `UPDATE_VECTORS` set it is written first,
/// and the run that wrote it fails all the same: only a run that wrote
/// nothing says the file is right.
pub fn held_to(path: &str, now: &str) {
    let update = std::env::var("UPDATE_VECTORS").is_ok();
    if let Err(why) = held(path, now, update) {
        panic!("{why}");
    }
}

/// [`held_to`], told whether it may write and saying why it does not pass.
pub fn held(path: &str, now: &str, update: bool) -> Result<(), String> {
    let read = std::fs::read_to_string(path).unwrap_or_default();
    if read == now {
        return Ok(());
    }
    if update {
        std::fs::write(path, now).map_err(|why| format!("{path}: {why}"))?;
        return Err(format!(
            "{path} differed and was written again: read what changed, \
             then run once more without UPDATE_VECTORS"
        ));
    }
    Err(format!(
        "{path} is not what this crate makes now; run once with \
         UPDATE_VECTORS=1 if the change is meant\n--- the file\n{read}\n--- now\n{now}"
    ))
}
