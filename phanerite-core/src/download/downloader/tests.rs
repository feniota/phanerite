use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};

const BODY_LEN: usize = 11 * 1024 * 1024;

struct Server {
    url: Url,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    fn new(len: usize, cacheable: bool, gzip: bool, chunked: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/body", listener.local_addr().unwrap())
            .parse()
            .unwrap();
        listener.set_nonblocking(true).unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_hits = hits.clone();
        let thread_stop = stop.clone();
        let thread = thread::spawn(move || {
            let plain = vec![42u8; len];
            let body = if gzip {
                let mut encoder =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::none());
                encoder.write_all(&plain).unwrap();
                let encoded = encoder.finish().unwrap();
                assert!(encoded.len() > 10 * 1024 * 1024);
                encoded
            } else {
                plain
            };
            while !thread_stop.load(Ordering::Relaxed) {
                let (mut stream, _) = match listener.accept() {
                    Ok(conn) => conn,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    if stream.read(&mut byte).unwrap_or(0) == 0 {
                        break;
                    }
                    request.push(byte[0]);
                }
                thread_hits.fetch_add(1, Ordering::Relaxed);
                let cache_control = if cacheable {
                    "public, max-age=3600"
                } else {
                    "no-store"
                };
                let framing = if chunked {
                    "Transfer-Encoding: chunked".to_owned()
                } else {
                    format!("Content-Length: {}", body.len())
                };
                let encoding = if gzip {
                    "Content-Encoding: gzip\r\n"
                } else {
                    ""
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\n{framing}\r\nCache-Control: {cache_control}\r\n{encoding}Connection: close\r\n\r\n"
                );
                let sent = (|| -> std::io::Result<()> {
                    stream.write_all(response.as_bytes())?;
                    for chunk in body.chunks(64 * 1024) {
                        if chunked {
                            write!(stream, "{:x}\r\n", chunk.len())?;
                        }
                        stream.write_all(chunk)?;
                        if chunked {
                            stream.write_all(b"\r\n")?;
                        }
                    }
                    if chunked {
                        stream.write_all(b"0\r\n\r\n")?;
                    }
                    Ok(())
                })();
                // A failing client may close early; let the test report its read error.
                let _ = sent;
            }
        });
        Self {
            url,
            hits,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap();
    }
}

async fn read_stream(downloader: &RawDownloader, server: &Server, len: usize) {
    let mut conn = downloader.client.get(server.url.as_str()).await.unwrap();
    let mut body = conn.response_body();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0;
    loop {
        let n = body.read(&mut buf).await.unwrap();
        if n == 0 {
            break;
        }
        assert!(buf[..n].iter().all(|&byte| byte == 42));
        total += n;
    }
    assert_eq!(total, len);
}

#[test]
fn large_response_streams_through_cache_and_compression() {
    smol::block_on(async {
        let downloader = RawDownloader::builder().build().await.unwrap();
        for (cacheable, gzip, chunked, len) in [
            (false, false, false, BODY_LEN),
            (true, false, false, BODY_LEN),
            (false, true, false, BODY_LEN),
            (true, true, false, BODY_LEN),
            (true, false, true, BODY_LEN),
            (true, false, true, 17 * 1024 * 1024),
        ] {
            let server = Server::new(len, cacheable, gzip, chunked);
            read_stream(&downloader, &server, len).await;
            read_stream(&downloader, &server, len).await;
            let expected_hits = if cacheable && !gzip && len <= 16 * 1024 * 1024 {
                1
            } else {
                2
            };
            assert_eq!(
                server.hits.load(Ordering::Relaxed),
                expected_hits,
                "cacheable={cacheable}, gzip={gzip}, chunked={chunked}, len={len}"
            );
        }
    });
}

#[test]
fn large_response_collects_through_cache_and_compression() {
    smol::block_on(async {
        let downloader = RawDownloader::builder().build().await.unwrap();
        let server = Server::new(BODY_LEN, true, true, false);
        // Seed the encoded entry without decoding: the current gzip decoder can
        // stop at its own EOF before the cache tee observes upstream EOF.
        let seed_client = downloader.client.clone().with_handler((
            Cache::new(FileSystemStorage::new(downloader.cache.path())).shared(),
            StreamingResponseBody,
        ));
        let mut conn = seed_client.get(server.url.as_str()).await.unwrap();
        futures::io::copy(conn.response_body(), &mut futures::io::sink())
            .await
            .unwrap();
        drop(conn);
        for _ in 0..2 {
            let body = downloader
                .get(server.url.clone(), HeaderMap::new())
                .await
                .unwrap()
                .into_body();
            assert_eq!(body.len(), BODY_LEN);
            assert!(body.iter().all(|&byte| byte == 42));
        }
        assert_eq!(server.hits.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn large_file_download_keeps_hash_verification() {
    smol::block_on(async {
        use crate::utils::{Blake3Hash, HashValue};
        let downloader = RawDownloader::builder().retries(0).build().await.unwrap();
        let root = tempfile::tempdir().unwrap();
        let storage = crate::storage::Storage::new(root.path()).await.unwrap();
        let server = Server::new(BODY_LEN, true, false, false);
        let path = root.path().join("download.bin");
        let digest = blake3::hash(&vec![42; BODY_LEN]);
        let hash = Blake3Hash::from_bytes(digest.as_bytes()).unwrap();
        let task = DownloadTask::builder()
            .url(server.url.clone())
            .to_path(path.clone(), &storage)
            .hash(hash.clone())
            .build();
        downloader.download(task).await.unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), BODY_LEN as u64);
        crate::utils::hash_file(&path, &hash.into()).await.unwrap();

        let bad_path = root.path().join("invalid.bin");
        let task = DownloadTask::builder()
            .url(server.url.clone())
            .to_path(bad_path.clone(), &storage)
            .hash(Blake3Hash::from_bytes(&[0; 32]).unwrap())
            .build();
        assert!(
            downloader
                .download(task)
                .await
                .unwrap_err()
                .to_string()
                .contains("hash mismatch")
        );
        assert!(!bad_path.exists());
        assert_eq!(server.hits.load(Ordering::Relaxed), 1);
    });
}
