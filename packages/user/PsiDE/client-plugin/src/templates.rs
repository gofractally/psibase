//! Embed the same project files used by the web and standalone hosts. A
//! command receives one save handle, so a project is one source archive.
use psibase_client_plugin::{command::Progress, envelope, host, Error, Result};
use std::io::{Cursor, Write};
use zip::{write::SimpleFileOptions, CompressionMethod, DateTime, ZipWriter};

enum Contents {
    Text(&'static str),
    Binary(&'static [u8]),
}

type Files = &'static [(&'static str, Contents)];

macro_rules! source {
    ($name:literal, $path:literal) => {
        (
            $path,
            Contents::Text(include_str!(concat!("../../templates/", $name, "/", $path))),
        )
    };
}

// Bytewise file order, fixed metadata and stored bytes keep a checkout
// independent of both the caller's clock and a compressor's version.
macro_rules! starter {
    ($name:literal $(, $module:literal)?) => {
        &[
            source!($name, "AGENTS.md"),
            source!($name, "README.md"),
            source!($name, "index.html"),
            source!($name, "pside.json"),
            source!($name, "pside.lock"),
            source!($name, "release/appstore/img/banner.svg"),
            source!($name, "release/appstore/img/icon.svg"),
            (
                "release/appstore/img/screenshot-1.jpg",
                Contents::Binary(include_bytes!(concat!(
                    "../../templates/", $name, "/release/appstore/img/screenshot-1.jpg"
                ))),
            ),
            source!($name, "release/appstore/listing.md"),
            source!($name, "release/profile.json"),
            source!($name, "release/psibase.json"),
            source!($name, "release/site/_csp"),
            source!($name, "release/terms-of-service.md"),
            $(source!($name, $module),)?
            source!($name, "src/main.tsx"),
            source!($name, "src/style.css"),
            source!($name, "test/listing.test.mjs"),
            source!($name, "test/project.test.mjs"),
            source!($name, "test/ui.json"),
        ]
    };
}

fn archive(name: &str, files: Files) -> zip::result::ZipResult<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(DateTime::DEFAULT)
        .unix_permissions(0o644);
    for (path, contents) in files {
        zip.start_file(format!("{name}/{path}"), options)?;
        match contents {
            Contents::Text(text) => zip.write_all(text.replace("__ACCOUNT__", name).as_bytes())?,
            Contents::Binary(bytes) => zip.write_all(bytes)?,
        }
    }
    Ok(zip.finish()?.into_inner())
}

pub async fn create(name: String, template: Option<String>) -> Result<Progress> {
    let files: Files = match template.as_deref().unwrap_or("react") {
        "react" => starter!("react"),
        "rust" => starter!("rust", "src/check.rs"),
        "cpp" => starter!("cpp", "src/check.cpp"),
        _ => return Err(Error::new("Unknown template. Run clpsi pside templates.")),
    };
    if !envelope::valid_app(&name) {
        return Err(Error::new(
            "Use a Psibase app name of up to 24 lowercase letters, digits and single hyphens. Start with a letter, avoid x- and end with a letter or digit.",
        ));
    }
    let bytes =
        archive(&name, files).map_err(|_| Error::new("Could not write the project archive."))?;
    let Some(file) = host::save_file(format!("{name}.zip")).await? else {
        return Ok(Progress::done(vec!["Cancelled. No project saved.".into()]));
    };
    for (i, part) in bytes.chunks(host::MAX_READ as usize).enumerate() {
        host::write_file(file.handle, i as u64 * host::MAX_READ as u64, part.to_vec()).await?;
    }
    host::finish_file(file.handle).await?;
    Ok(Progress::done(vec![format!(
        "Saved {}. Extract it and open the {name} folder in PsiDE.",
        file.name
    )]))
}
