//! Persistence: one JSON file in ~/Library/Application Support/pawel-todo/.
//! Writes are atomic (tmp + rename) and the previous version is kept as data.json.bak.

use crate::model::Data;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    if let Ok(d) = std::env::var("PAWEL_TODO_DIR") {
        return PathBuf::from(d);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("pawel-todo")
}

pub fn path() -> PathBuf {
    dir().join("data.json")
}

pub fn load() -> Data {
    let p = path();
    match fs::read_to_string(&p) {
        Ok(s) => match serde_json::from_str(&s) {
            Ok(d) => d,
            Err(e) => {
                // Never silently overwrite a file we could not parse.
                let broken = p.with_extension(format!("broken-{}.json", crate::model::now()));
                let _ = fs::copy(&p, &broken);
                eprintln!("pawel-todo: cannot parse {}: {e}; copied to {}", p.display(), broken.display());
                Data::default()
            }
        },
        Err(_) => Data::default(),
    }
}

pub fn save(d: &Data) -> std::io::Result<()> {
    let dir = dir();
    fs::create_dir_all(&dir)?;
    let p = path();
    let tmp = dir.join("data.json.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(serde_json::to_string_pretty(d)?.as_bytes())?;
        f.sync_all()?;
    }
    if p.exists() {
        let _ = fs::copy(&p, dir.join("data.json.bak"));
    }
    fs::rename(&tmp, &p)
}
