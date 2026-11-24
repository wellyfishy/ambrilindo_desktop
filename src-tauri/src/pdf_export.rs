//! HTML -> PDF with headless Microsoft Edge (results booklet, bracket roster).
//!
//! The page sends its images once each as `assets` (name -> data URL) and refers to them as
//! `assets/<name>` in the HTML. Before, every logo of every bracket was inlined as its own data
//! URL: one booklet became a single HTML of hundreds of MB, which froze the app while it was
//! built and sent, and the save dialog only opened afterwards.

use base64::Engine;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Edge gets this long to print; a hung Edge is killed instead of blocking forever.
const EDGE_TIMEOUT_SECS: u64 = 300;
static JOB_COUNTER: AtomicU64 = AtomicU64::new(1);
static PDF_SEMAPHORE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

fn edge_exe() -> Result<PathBuf, String> {
    let mut candidates: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
        PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
    ];
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(local_app);
        candidates.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
        candidates.push(base.join(r"Google\Chrome\Application\chrome.exe"));
    }
    candidates
        .into_iter()
        .find(|p| p.exists())
        .ok_or_else(|| "Microsoft Edge / Google Chrome tidak ditemukan di sistem ini untuk rendering PDF.".to_string())
}

fn percent_encode_file_url(path: &Path) -> String {
    let slash_path = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file:///");
    for (idx, b) in slash_path.bytes().enumerate() {
        let keep_colon = idx == 1 && b == b':';
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') || keep_colon {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Only plain file names inside the job folder (no paths, no "..", no leading dot).
fn safe_asset_name(name: &str) -> Option<&str> {
    let ok = !name.is_empty()
        && !name.starts_with('.')
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
        && !name.contains("..");
    ok.then_some(name)
}

fn decode_data_url(data_url: &str) -> Option<Vec<u8>> {
    let (_, b64) = data_url.split_once(";base64,")?;
    base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()
}

/// Renders `html` (+ its assets) to a PDF at `target`. Uses its own temp folder and its own Edge
/// profile, so an Edge window the user has open never makes the headless print wait.
pub async fn render_html_to_pdf(html: &str, assets: &HashMap<String, String>, target: &Path) -> Result<(), String> {
    let _permit = PDF_SEMAPHORE
        .acquire()
        .await
        .map_err(|e| format!("Gagal memperoleh antrean PDF: {}", e))?;
    let edge = edge_exe()?;
    let seq = JOB_COUNTER.fetch_add(1, Ordering::Relaxed);
    let job = std::env::temp_dir().join(format!(
        "ambrilindo_pdf_{}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis(),
        seq
    ));
    let asset_dir = job.join("assets");
    let html_owned = html.to_string();
    let decoded_assets: Vec<(String, Vec<u8>)> = assets
        .iter()
        .filter_map(|(k, v)| Some((safe_asset_name(k)?.to_string(), decode_data_url(v)?)))
        .collect();
    let html_path = job.join("index.html");
    let asset_dir_clone = asset_dir.clone();
    let html_path_clone = html_path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        std::fs::create_dir_all(&asset_dir_clone)
            .map_err(|e| format!("Gagal membuat folder sementara: {}", e))?;
        for (name, bytes) in decoded_assets {
            std::fs::write(asset_dir_clone.join(name), bytes)
                .map_err(|e| format!("Gagal menulis gambar sementara: {}", e))?;
        }
        std::fs::write(&html_path_clone, html_owned)
            .map_err(|e| format!("Gagal menulis temporary HTML: {}", e))?;
        Ok(())
    })
    .await
    .map_err(|e| format!("Task persiapan PDF gagal: {}", e))??;

    let result = async {
        // Edge prints into the job folder (a plain temp path it can always write); the app then
        // copies the PDF to the chosen place, so a refused or locked target gives a real error
        // (access denied, file open in a viewer, protected folder) instead of a silent no-PDF.
        let job_pdf = job.join("out.pdf");
        let file_url = percent_encode_file_url(&html_path);
        let mut cmd = tokio::process::Command::new(&edge);
        cmd.arg("--headless")
            .arg("--disable-gpu")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-extensions")
            .arg("--enable-logging=stderr")
            .arg(format!("--user-data-dir={}", job.join("profile").to_string_lossy()))
            .arg("--no-pdf-header-footer")
            .arg(format!("--print-to-pdf={}", job_pdf.to_string_lossy()))
            .arg(&file_url)
            // Windows starts apps opened from Explorer with __COMPAT_LAYER=DetectorsAppHealth,
            // and children inherit it. Edge under any compat layer quits in 0.1 s without a
            // PDF and without a word ("Edge selesai tanpa membuat file PDF"), so it never gets it.
            .env_remove("__COMPAT_LAYER")
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            // no console window flashing up
            cmd.creation_flags(0x0800_0000);
        }
        let output = tokio::time::timeout(std::time::Duration::from_secs(EDGE_TIMEOUT_SECS), cmd.output())
            .await
            .map_err(|_| format!("Edge tidak selesai membuat PDF dalam {} detik.", EDGE_TIMEOUT_SECS))?
            .map_err(|e| format!("Gagal menjalankan Edge PDF printer: {}", e))?;
        let log = format!(
            "exit: {:?}
--- stderr ---
{}
--- stdout ---
{}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
        let log_path = job.join("edge_log.txt");
        let _ = tokio::fs::write(&log_path, &log).await;
        if !job_pdf.exists() {
            let tail: String = String::from_utf8_lossy(&output.stderr).lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
            return Err(format!(
                "Edge selesai tanpa membuat file PDF (kode keluar {:?}). {} File kerja disimpan untuk diperiksa: {}",
                output.status.code(),
                tail,
                job.to_string_lossy()
            ));
        }
        let target_buf = target.to_path_buf();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            if let Some(parent) = target_buf.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::copy(&job_pdf, &target_buf).map_err(|e| {
                format!(
                    "PDF sudah dibuat, tetapi gagal disalin ke {}: {}. Tutup file PDF itu bila sedang terbuka, atau pilih folder lain.",
                    target_buf.to_string_lossy(),
                    e
                )
            })?;
            Ok(())
        })
        .await
        .map_err(|e| format!("Task salin PDF gagal: {}", e))??;
        Ok(())
    }
    .await;
    // Keep the job folder when Edge made nothing, so the run can be checked; else clean up.
    let keep = matches!(&result, Err(e) if e.contains("File kerja disimpan"));
    if !keep {
        let job_cleanup = job.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = std::fs::remove_dir_all(&job_cleanup);
        })
        .await;
    }
    result
}

/// A temp PDF path for the LAN API (the bytes go back over HTTP).
pub fn temp_pdf_path() -> PathBuf {
    let seq = JOB_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "ambrilindo_api_booklet_{}_{}.pdf",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis(),
        seq
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_names_stay_inside_the_job_folder() {
        assert_eq!(safe_asset_name("img_3.png"), Some("img_3.png"));
        assert_eq!(safe_asset_name(".hidden.png"), None);
        assert_eq!(safe_asset_name("../x.png"), None);
        assert_eq!(safe_asset_name("a/b.png"), None);
        assert_eq!(safe_asset_name("C:\\x.png"), None);
        assert_eq!(safe_asset_name(""), None);
    }

    #[test]
    fn file_url_percent_encodes_special_chars() {
        let p = Path::new(r"C:\Temp\my folder\file #1?.html");
        assert_eq!(percent_encode_file_url(p), "file:///C:/Temp/my%20folder/file%20%231%3F.html");
    }

    #[test]
    fn temp_pdf_paths_are_unique() {
        assert_ne!(temp_pdf_path(), temp_pdf_path());
    }

    /// Real Edge print with one image asset (Windows with Edge only; run with --ignored).
    #[tokio::test]
    #[ignore]
    async fn edge_prints_html_with_assets() {
        // 1x1 red PNG
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
        let mut assets = HashMap::new();
        assets.insert("img_0.png".to_string(), png.to_string());
        let html = "<html><body><h1>Uji PDF</h1><img src=\"assets/img_0.png\" width=\"50\" height=\"50\"></body></html>";
        let target = std::env::temp_dir().join(format!("ambrilindo_pdf_test_{}.pdf", std::process::id()));
        let started = std::time::Instant::now();
        render_html_to_pdf(html, &assets, &target).await.expect("pdf");
        let bytes = std::fs::read(&target).unwrap();
        assert!(bytes.starts_with(b"%PDF"), "a PDF file");
        eprintln!("PDF {} bytes in {:?}", bytes.len(), started.elapsed());
        let _ = std::fs::remove_file(&target);
    }

    /// A booklet-sized job: many pages, many repeated logo references, target path with spaces.
    #[tokio::test]
    #[ignore]
    async fn edge_prints_a_large_document() {
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
        let mut assets = HashMap::new();
        for i in 0..40 {
            assets.insert(format!("img_{i}.png"), png.to_string());
        }
        let mut html = String::from("<html><head><style>@page{size:A4 landscape;margin:6mm} .p{page-break-after:always}</style></head><body>");
        for page in 0..250 {
            html.push_str(&format!("<div class=\"p\"><h2>Bagan {page}</h2>"));
            for k in 0..32 {
                html.push_str(&format!("<div>Atlet {k} <img src=\"assets/img_{}.png\" width=16 height=16></div>", k % 40));
            }
            html.push_str("</div>");
        }
        html.push_str("</body></html>");
        // As when the app is opened from Explorer: Windows sets this and children inherit it.
        unsafe { std::env::set_var("__COMPAT_LAYER", "DetectorsAppHealth") };
        let dir = std::env::temp_dir().join("ambrilindo pdf uji spasi");
        let target = dir.join("Buku Hasil PORPROV.pdf");
        let started = std::time::Instant::now();
        let res = render_html_to_pdf(&html, &assets, &target).await;
        eprintln!("LARGE result={:?} in {:?} size={:?}", res, started.elapsed(), std::fs::metadata(&target).map(|m| m.len()));
        let _ = std::fs::remove_dir_all(&dir);
        res.unwrap();
    }

    #[test]
    fn data_urls_decode() {
        assert_eq!(decode_data_url("data:image/png;base64,aGk="), Some(b"hi".to_vec()));
        assert_eq!(decode_data_url("http://x/y.png"), None);
    }
}
