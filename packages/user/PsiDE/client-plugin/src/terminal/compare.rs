//! Exact comparison of the files returned by the picker. No operation
//! here executes, authenticates or rebuilds either release.
use super::{host, own_view, BTreeMap, Error, Folder, Progress, Result};

fn group(files: Vec<host::Picked>) -> Result<[Folder; 2]> {
    let mut roots = BTreeMap::<String, Folder>::new();
    if files.len() > 65_536 {
        return Err(Error::new("Too many files."));
    }
    for file in files {
        let (root, relative) = file
            .path
            .split_once('/')
            .ok_or_else(|| Error::new("Choose two release folders."))?;
        if file.path.contains('\\')
            || file.path.chars().any(char::is_control)
            || file.path.split('/').any(|p| matches!(p, "" | "." | ".."))
            || relative.rsplit('/').next() != Some(&file.name)
        {
            return Err(Error::new("Invalid release path."));
        }
        let path = relative.to_owned();
        let folder = roots.entry(root.into()).or_default();
        if folder.insert(path, file).is_some() {
            return Err(Error::new(
                "Use two distinct folder names and unique paths.",
            ));
        }
    }
    let [a, b]: [Folder; 2] = roots
        .into_values()
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| Error::new("Choose two release folders with different names."))?;
    if !a.contains_key("psibase.json") || !b.contains_key("psibase.json") {
        return Err(Error::new("Both releases must include psibase.json."));
    }
    if let Some(path) = a
        .keys()
        .chain(b.keys())
        .find(|path| !a.contains_key(*path) || !b.contains_key(*path))
    {
        return Err(Error::new(format!(
            "File present in only one release: {path}"
        )));
    }
    Ok([a, b])
}

pub(super) async fn run() -> Result<Progress> {
    own_view()?;
    let [a, b] = group(
        host::pick_files(host::PickOptions {
            title: "Choose two built releases".into(),
            folders: true,
            multiple: true,
            ..Default::default()
        })
        .await?,
    )?;
    let mut total = 0u64;
    for (path, left) in &a {
        let right = &b[path];
        if left.size != right.size {
            return Err(Error::new(format!("Different lengths: {path}")));
        }
        total = total
            .checked_add(left.size)
            .ok_or_else(|| Error::new("Invalid byte count."))?;
        let mut offset = 0;
        loop {
            // Request one extra byte on the last chunk, including empty
            // files, so growth after selection cannot be silently accepted.
            let remaining = left.size - offset;
            let take = remaining.saturating_add(1).min(u64::from(host::MAX_READ)) as u32;
            let x = host::read_file(left.handle, offset, take).await?;
            let y = host::read_file(right.handle, offset, take).await?;
            let expected = remaining.min(u64::from(take)) as usize;
            if x.len() != expected || y.len() != expected {
                return Err(Error::new(format!(
                    "File changed during comparison: {path}"
                )));
            }
            if x != y {
                return Err(Error::new(format!("Different bytes: {path}")));
            }
            if remaining < u64::from(take) {
                break;
            }
            offset += u64::from(take);
        }
    }
    Ok(Progress::done(vec![
        format!("Matched {} selected files, {total} bytes per release.", a.len()),
        "File comparison only. Hidden files may be omitted. No build or network verification was performed.".into(),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(path: &str) -> host::Picked {
        host::Picked {
            path: path.into(),
            name: path.rsplit('/').next().unwrap().into(),
            ..Default::default()
        }
    }

    #[test]
    fn groups_by_folder_and_rejects_ambiguous_or_missing_paths() {
        let inputs = || vec![pick("a/psibase.json"), pick("b/psibase.json")];
        assert!(group(inputs()).is_ok());
        for path in [
            "a/site/only.html",
            "a/psibase.json",
            "b/../x",
            "c/psibase.json",
            "file",
            "b/\x1b",
        ] {
            let mut bad = inputs();
            bad.push(pick(path));
            assert!(group(bad).is_err());
        }
    }
}
