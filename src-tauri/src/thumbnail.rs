use sha2::{Digest, Sha256};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tokio::sync::Mutex;

pub const DEFAULT_MAX_CACHE_BYTES: u64 = 50 * 1024 * 1024;
const TEMP_PREFIX: &str = ".tmp-";

/// Returns `%LOCALAPPDATA%\use-full-downloader\cache\thumbs` (or the platform local-data equivalent).
pub fn default_cache_dir() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|dirs| {
        dirs.data_local_dir()
            .join("use-full-downloader")
            .join("cache")
            .join("thumbs")
    })
}

pub struct ThumbnailCache {
    cache_dir: PathBuf,
    max_bytes: u64,
    write_lock: Mutex<()>,
}

impl ThumbnailCache {
    pub fn new(cache_dir: PathBuf, max_bytes: u64) -> Self {
        Self {
            cache_dir,
            max_bytes,
            write_lock: Mutex::new(()),
        }
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    fn entry_path(&self, url: &str) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(url.as_bytes());
        let key = hex::encode(hasher.finalize());
        self.cache_dir.join(format!("{key}.img"))
    }

    fn touch_mtime(path: &Path) {
        if let Ok(file) = OpenOptions::new().write(true).open(path) {
            let _ = file.set_modified(SystemTime::now());
        }
    }

    async fn evict_over_limit(&self, protected_path: &Path) {
        let Ok(mut read_dir) = tokio::fs::read_dir(&self.cache_dir).await else {
            return;
        };

        let mut entries: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        let mut total_bytes: u64 = 0;

        while let Ok(Some(entry)) = read_dir.next_entry().await {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with(TEMP_PREFIX) {
                continue;
            }
            let Ok(meta) = entry.metadata().await else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let len = meta.len();
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            total_bytes = total_bytes.saturating_add(len);
            entries.push((entry.path(), len, modified));
        }

        if total_bytes <= self.max_bytes {
            return;
        }

        entries.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));

        for (path, len, _) in entries {
            if total_bytes <= self.max_bytes {
                break;
            }
            if path == protected_path {
                continue;
            }
            if tokio::fs::remove_file(&path).await.is_ok() {
                total_bytes = total_bytes.saturating_sub(len);
            }
        }
    }

    pub async fn fetch_or_get(
        &self,
        client: &reqwest::Client,
        url: &str,
    ) -> Result<Vec<u8>, String> {
        let parsed = reqwest::Url::parse(url).map_err(|e| format!("Invalid thumbnail URL: {e}"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(format!("Unsupported thumbnail URL scheme: {}", parsed.scheme()));
        }

        let path = self.entry_path(url);
        if let Ok(bytes) = tokio::fs::read(&path).await {
            Self::touch_mtime(&path);
            return Ok(bytes);
        }

        let response = client
            .get(parsed)
            .send()
            .await
            .map_err(|e| format!("Failed to fetch thumbnail: {e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "Thumbnail request failed with HTTP {}",
                response.status().as_u16()
            ));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|e| format!("Failed to read thumbnail body: {e}"))?
            .to_vec();

        let _guard = self.write_lock.lock().await;
        tokio::fs::create_dir_all(&self.cache_dir)
            .await
            .map_err(|e| format!("Failed to create thumbnail cache directory: {e}"))?;

        let tmp_path = self
            .cache_dir
            .join(format!("{TEMP_PREFIX}{}.part", uuid::Uuid::new_v4()));
        if let Err(err) = tokio::fs::write(&tmp_path, &bytes).await {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(format!("Failed to write thumbnail cache entry: {err}"));
        }
        if let Err(err) = tokio::fs::rename(&tmp_path, &path).await {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(format!("Failed to commit thumbnail cache entry: {err}"));
        }

        self.evict_over_limit(&path).await;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn start_server(
        payloads: HashMap<String, Vec<u8>>,
    ) -> (String, Arc<Mutex<HashMap<String, usize>>>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local_addr");
        let hits = Arc::new(Mutex::new(HashMap::new()));
        let hits_clone = Arc::clone(&hits);

        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let payloads = payloads.clone();
                let hits = Arc::clone(&hits_clone);
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let Ok(n) = socket.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/")
                        .to_string();
                    *hits.lock().unwrap().entry(path.clone()).or_insert(0) += 1;

                    let (status, body) = match payloads.get(&path) {
                        Some(b) => ("200 OK", b.as_slice()),
                        None => ("404 Not Found", b"not found".as_slice()),
                    };
                    let header = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(body).await;
                });
            }
        });

        (format!("http://{addr}"), hits, handle)
    }

    fn cache_files(dir: &Path) -> Vec<(PathBuf, u64)> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                meta.is_file().then_some((e.path(), meta.len()))
            })
            .collect()
    }

    #[test]
    fn default_cache_dir_ends_with_expected_suffix() {
        let dir = default_cache_dir().expect("default_cache_dir should resolve on desktop OS");
        assert!(
            dir.ends_with(Path::new("use-full-downloader").join("cache").join("thumbs")),
            "unexpected cache dir: {dir:?}"
        );
    }

    #[tokio::test]
    async fn thumbnail_cache_evicts_oldest_over_limit() {
        let mut payloads = HashMap::new();
        let b1 = vec![1u8; 40];
        let b2 = vec![2u8; 40];
        let b3 = vec![3u8; 40];
        payloads.insert("/img1".to_string(), b1.clone());
        payloads.insert("/img2".to_string(), b2.clone());
        payloads.insert("/img3".to_string(), b3.clone());
        let (base, _hits, server) = start_server(payloads).await;

        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ThumbnailCache::new(dir.path().to_path_buf(), 100);
        let client = reqwest::Client::new();

        assert_eq!(
            cache.fetch_or_get(&client, &format!("{base}/img1")).await.unwrap(),
            b1
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(
            cache.fetch_or_get(&client, &format!("{base}/img2")).await.unwrap(),
            b2
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(
            cache.fetch_or_get(&client, &format!("{base}/img3")).await.unwrap(),
            b3
        );

        let files = cache_files(dir.path());
        let total_bytes: u64 = files.iter().map(|(_, len)| len).sum();
        assert!(total_bytes <= 100, "cache exceeded max_bytes: {total_bytes}");
        assert_eq!(files.len(), 2, "oldest entry should be evicted");

        let contents: Vec<Vec<u8>> = files
            .iter()
            .map(|(p, _)| std::fs::read(p).unwrap())
            .collect();
        assert!(!contents.contains(&b1), "oldest entry (img1) must be evicted");
        assert!(contents.contains(&b2), "second entry (img2) must remain");
        assert!(contents.contains(&b3), "newest entry (img3) must remain");

        server.abort();
    }

    #[tokio::test]
    async fn thumbnail_cache_hit_skips_http_and_refreshes_lru() {
        let mut payloads = HashMap::new();
        let ba = vec![b'a'; 40];
        let bb = vec![b'b'; 40];
        let bc = vec![b'c'; 40];
        payloads.insert("/a".to_string(), ba.clone());
        payloads.insert("/b".to_string(), bb.clone());
        payloads.insert("/c".to_string(), bc.clone());
        let (base, hits, server) = start_server(payloads).await;

        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ThumbnailCache::new(dir.path().to_path_buf(), 100);
        let client = reqwest::Client::new();

        cache.fetch_or_get(&client, &format!("{base}/a")).await.unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
        cache.fetch_or_get(&client, &format!("{base}/b")).await.unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;

        // Access /a again: must be served from disk cache and become newer than /b.
        let hit_bytes = cache.fetch_or_get(&client, &format!("{base}/a")).await.unwrap();
        assert_eq!(hit_bytes, ba);
        assert_eq!(hits.lock().unwrap().get("/a").copied(), Some(1));

        tokio::time::sleep(Duration::from_millis(30)).await;
        cache.fetch_or_get(&client, &format!("{base}/c")).await.unwrap();

        let files = cache_files(dir.path());
        assert_eq!(files.len(), 2);
        let contents: Vec<Vec<u8>> = files
            .iter()
            .map(|(p, _)| std::fs::read(p).unwrap())
            .collect();
        assert!(contents.contains(&ba), "recently accessed /a must remain");
        assert!(contents.contains(&bc), "newest /c must remain");
        assert!(!contents.contains(&bb), "least recently used /b must be evicted");

        server.abort();
    }
}
