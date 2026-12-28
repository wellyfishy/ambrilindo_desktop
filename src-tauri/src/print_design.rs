//! Designs of the printed documents (channel Cetak): one JSON file per event and document beside
//! the database, own templates in the same folder, pictures in the media folder.
//! Everything hangs on the database that is open; without one nothing is written anywhere.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::db::DatabaseManager;

/// What a save answers when somebody else has saved in the meantime.
pub const CONFLICT: &str = "DESAIN_BERUBAH";
const DOCS: [&str; 2] = ["hasil", "roster_bagan"];
const MAX_PICTURE: usize = 12 * 1024 * 1024;

/// Reading the number of a file and writing the next one belong together.
static WRITING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Deserialize)]
struct Stored {
    rev: i64,
    design: Value,
}

fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    let part = path.with_extension("json.part");
    std::fs::write(&part, text).map_err(|e| format!("Desain gagal ditulis: {}", e))?;
    std::fs::rename(&part, path).map_err(|e| format!("Desain gagal ditulis: {}", e))
}

fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

impl DatabaseManager {
    fn design_folder(&self) -> Result<PathBuf, String> {
        self.get_db_path()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .ok_or_else(|| "Database belum dibuka".to_string())
    }

    fn design_file(&self, event_id: i64, doc: &str) -> Result<PathBuf, String> {
        if event_id <= 0 || !DOCS.contains(&doc) {
            return Err("Dokumen tidak dikenal".into());
        }
        Ok(self.design_folder()?.join(format!("print_design_{}_{}.json", event_id, doc)))
    }

    /// `{ rev, design, broken }`; rev 0 = never saved, broken = there is a file nobody can read.
    pub async fn get_print_design(&self, event_id: i64, doc: &str) -> Result<Value, String> {
        let path = self.design_file(event_id, doc)?;
        if !path.exists() {
            return Ok(json!({ "rev": 0, "design": null, "broken": false }));
        }
        let text = std::fs::read_to_string(&path).map_err(|e| format!("Desain gagal dibuka: {}", e))?;
        Ok(match serde_json::from_str::<Stored>(&text) {
            Ok(s) => json!({ "rev": s.rev, "design": s.design, "broken": false }),
            Err(_) => json!({ "rev": 0, "design": null, "broken": true }),
        })
    }

    /// Saves on top of revision `rev` and returns the new one. A file that cannot be read is
    /// kept beside it.
    pub async fn save_print_design(&self, event_id: i64, doc: &str, design: Value, rev: i64) -> Result<i64, String> {
        let path = self.design_file(event_id, doc)?;
        let _one = WRITING.lock().await;
        let mut now = 0;
        if path.exists() {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("Desain gagal dibuka: {}", e))?;
            match serde_json::from_str::<Stored>(&text) {
                Ok(s) if s.design["version"] == 1 || s.design.is_null() => now = s.rev,
                // Not readable, or from another version of the app
                other => {
                    now = other.map_or(0, |s| s.rev);
                    let _ = std::fs::copy(&path, path.with_extension("json.rusak"));
                }
            }
        }
        if now != rev {
            return Err(CONFLICT.into());
        }
        write_whole(&path, &json!({ "rev": now + 1, "design": design }).to_string())?;
        Ok(now + 1)
    }

    /// Stores a picture once, named after its content. Returns the media path.
    pub async fn save_print_picture(&self, data_url: &str) -> Result<String, String> {
        use base64::Engine;
        let media = self.get_media_dir().ok_or_else(|| "Database belum dibuka".to_string())?;
        let raw = data_url.find(";base64,").map_or(data_url, |i| &data_url[i + 8..]);
        let bytes = base64::engine::general_purpose::STANDARD.decode(raw.trim()).map_err(|_| "Gambar tidak bisa dibaca".to_string())?;
        if bytes.len() > MAX_PICTURE {
            return Err("Gambarnya terlalu besar".into());
        }
        let ext = picture_type(&bytes).ok_or_else(|| "Gambar harus PNG, JPG, atau WebP".to_string())?;
        let name: String = Sha256::digest(&bytes).iter().take(12).map(|b| format!("{:02x}", b)).collect();
        let dir = media.join("print_design");
        std::fs::create_dir_all(&dir).map_err(|e| format!("Gambar gagal disimpan: {}", e))?;
        let file = dir.join(format!("{}.{}", name, ext));
        if !file.exists() {
            tokio::fs::write(&file, &bytes).await.map_err(|e| format!("Gambar gagal disimpan: {}", e))?;
        }
        Ok(format!("print_design/{}.{}", name, ext))
    }

    /// Own templates of a document, the newest first: `[{ id, name, doc, saved, design }]`
    pub async fn get_print_templates(&self, doc: &str) -> Result<Vec<Value>, String> {
        let mut found: Vec<Value> = std::fs::read_dir(self.design_folder()?)
            .map_err(|e| format!("Templat gagal dibuka: {}", e))?
            .flatten()
            .filter(|f| {
                let name = f.file_name().to_string_lossy().to_string();
                name.starts_with("print_template_") && name.ends_with(".json")
            })
            .filter_map(|f| serde_json::from_str::<Value>(&std::fs::read_to_string(f.path()).ok()?).ok())
            .filter(|t| t["doc"] == doc)
            .collect();
        found.sort_by_key(|t| std::cmp::Reverse(t["saved"].as_i64().unwrap_or(0)));
        Ok(found)
    }

    fn template_file(&self, id: &str) -> Result<PathBuf, String> {
        if id.is_empty() || id.len() > 40 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("Templat tidak dikenal".into());
        }
        Ok(self.design_folder()?.join(format!("print_template_{}.json", id)))
    }

    pub async fn save_print_template(&self, doc: &str, name: &str, design: Value) -> Result<Value, String> {
        if !DOCS.contains(&doc) {
            return Err("Dokumen tidak dikenal".into());
        }
        let name: String = name.trim().chars().take(60).collect();
        if name.is_empty() {
            return Err("Isi nama templatnya".into());
        }
        let _one = WRITING.lock().await;
        let mut saved = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        while self.template_file(&format!("t{}", saved))?.exists() {
            saved += 1;
        }
        let id = format!("t{}", saved);
        let template = json!({ "id": id, "name": name, "doc": doc, "saved": saved, "design": design });
        write_whole(&self.template_file(&id)?, &template.to_string())?;
        Ok(template)
    }

    pub async fn delete_print_template(&self, id: &str) -> Result<(), String> {
        let path = self.template_file(id)?;
        if path.exists() {
            std::fs::remove_file(path).map_err(|e| format!("Templat gagal dihapus: {}", e))?;
        }
        Ok(())
    }

    /// The event is gone: so are its designs. Pictures stay, a template may use them.
    pub(crate) fn remove_print_designs(&self, event_id: i64) {
        for doc in DOCS {
            if let Ok(path) = self.design_file(event_id, doc) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn design_is_kept_with_its_revision() {
        let Some(t) = crate::test_support::real_db_copy().await else { return };
        let (db, dir) = (&t.db, &t.dir);
        assert_eq!(db.get_print_design(7, "hasil").await.unwrap(), json!({ "rev": 0, "design": null, "broken": false }));
        assert_eq!(db.save_print_design(7, "hasil", json!({ "a": 1 }), 0).await.unwrap(), 1);
        assert_eq!(db.save_print_design(7, "hasil", json!({ "a": 2 }), 1).await.unwrap(), 2);
        // another laptop still has the first one
        assert_eq!(db.save_print_design(7, "hasil", json!({ "a": 3 }), 1).await.unwrap_err(), CONFLICT);
        assert_eq!(db.get_print_design(7, "hasil").await.unwrap()["design"], json!({ "a": 2 }));
        assert_eq!(db.get_print_design(7, "roster_bagan").await.unwrap()["rev"], 0);
        assert!(db.save_print_design(7, "../x", json!({}), 0).await.is_err());
        db.remove_print_designs(7);
        assert_eq!(db.get_print_design(7, "hasil").await.unwrap()["rev"], 0);
    }

    #[tokio::test]
    async fn broken_file_is_set_aside() {
        let Some(t) = crate::test_support::real_db_copy().await else { return };
        let (db, dir) = (&t.db, &t.dir);
        std::fs::write(dir.join("print_design_3_hasil.json"), "{ half").unwrap();
        assert_eq!(db.get_print_design(3, "hasil").await.unwrap()["broken"], true);
        assert_eq!(db.save_print_design(3, "hasil", json!({}), 0).await.unwrap(), 1);
        assert_eq!(std::fs::read_to_string(dir.join("print_design_3_hasil.json.rusak")).unwrap(), "{ half");
    }

    #[tokio::test]
    async fn pictures_and_templates() {
        let Some(t) = crate::test_support::real_db_copy().await else { return };
        let (db, dir) = (&t.db, &t.dir);
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let path = db.save_print_picture(png).await.unwrap();
        assert_eq!(path, db.save_print_picture(png).await.unwrap());
        assert!(dir.join("media").join(&path).is_file());
        assert!(db.save_print_picture("data:image/png;base64,aGFsbG8=").await.is_err());
        let t = db.save_print_template("hasil", " Kejurda ", json!({ "pages": [] })).await.unwrap();
        assert_eq!(t["name"], "Kejurda");
        assert_eq!(db.get_print_templates("hasil").await.unwrap().len(), 1);
        assert_eq!(db.get_print_templates("roster_bagan").await.unwrap().len(), 0);
        assert!(db.delete_print_template("../db").await.is_err());
        db.delete_print_template(t["id"].as_str().unwrap()).await.unwrap();
        assert!(db.get_print_templates("hasil").await.unwrap().is_empty());
    }
}
