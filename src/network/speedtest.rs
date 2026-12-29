use chrono::Local;
use serde::Deserialize;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// Reputable public speed test server descriptor (Cloudflare Edge or LibreSpeed public server).
#[derive(Debug, Clone, PartialEq)]
pub struct SpeedTestServer {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub location: String,
    pub hostname: String,
    pub ping_url: String,
    pub download_url: String,
    pub upload_url: String,
    pub is_cloudflare: bool,
    pub measured_ping_ms: Option<f64>,
}

impl SpeedTestServer {
    /// Built-in primary server: Cloudflare's public global Anycast edge speed test infrastructure.
    /// Exact edge city/country is resolved live from `https://speed.cloudflare.com/meta`.
    pub fn cloudflare_default() -> Self {
        Self {
            id: "cloudflare-edge".to_string(),
            name: "Cloudflare Global Edge".to_string(),
            provider: "Cloudflare".to_string(),
            location: "Auto Edge PoP".to_string(),
            hostname: "speed.cloudflare.com".to_string(),
            ping_url: "https://speed.cloudflare.com/__down?bytes=0".to_string(),
            download_url: "https://speed.cloudflare.com/__down?bytes=25000000".to_string(),
            upload_url: "https://speed.cloudflare.com/__up".to_string(),
            is_cloudflare: true,
            measured_ping_ms: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedTestPhase {
    Idle,
    Connecting,
    Ping,
    Jitter,
    Download,
    Upload,
    Completed,
    Cancelled,
    Error,
}

impl SpeedTestPhase {
    pub fn label(self) -> &'static str {
        match self {
            SpeedTestPhase::Idle => "Ready",
            SpeedTestPhase::Connecting => "Connecting to test server...",
            SpeedTestPhase::Ping => "Measuring ping...",
            SpeedTestPhase::Jitter => "Measuring jitter...",
            SpeedTestPhase::Download => "Measuring download speed...",
            SpeedTestPhase::Upload => "Measuring upload speed...",
            SpeedTestPhase::Completed => "Test Completed",
            SpeedTestPhase::Cancelled => "Test Cancelled",
            SpeedTestPhase::Error => "Test Failed",
        }
    }

    pub fn is_running(self) -> bool {
        matches!(
            self,
            SpeedTestPhase::Connecting
                | SpeedTestPhase::Ping
                | SpeedTestPhase::Jitter
                | SpeedTestPhase::Download
                | SpeedTestPhase::Upload
        )
    }
}

#[derive(Debug, Clone)]
pub enum SpeedTestEvent {
    PhaseChanged {
        phase: SpeedTestPhase,
        progress: f32, // 0.0 ..= 1.0
    },
    ServerResolved {
        server: SpeedTestServer,
    },
    PingMeasured {
        ping_ms: f64,
        jitter_ms: f64,
    },
    LiveSpeed {
        phase: SpeedTestPhase,
        mbps: f64,
        progress: f32,
    },
    Completed {
        download_mbps: f64,
        upload_mbps: f64,
        ping_ms: f64,
        jitter_ms: f64,
        packet_loss_pct: Option<f64>,
        duration_secs: f64,
        server: SpeedTestServer,
        timestamp: String,
    },
    Cancelled,
    Error(String),
}

/// Core speed calculation formula: `Mbps = (bytes * 8) / elapsed_secs / 1_000_000`.
pub fn bytes_to_mbps(bytes: u64, elapsed_secs: f64) -> f64 {
    if elapsed_secs <= 0.0 || bytes == 0 {
        return 0.0;
    }
    (bytes as f64 * 8.0) / elapsed_secs / 1_000_000.0
}

/// Compute median latency and mean consecutive jitter from RTT samples (in ms).
pub fn compute_ping_and_jitter(samples_ms: &[f64]) -> (f64, f64) {
    if samples_ms.is_empty() {
        return (0.0, 0.0);
    }
    let mut sorted = samples_ms.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = sorted.len() / 2;
    let median = if sorted.len() % 2 == 0 {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    };

    let jitter = if samples_ms.len() >= 2 {
        let sum_diff: f64 = samples_ms
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .sum();
        sum_diff / (samples_ms.len() - 1) as f64
    } else {
        0.0
    };

    (median, jitter)
}

fn build_agent(timeout_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(timeout_secs))
        .timeout_write(Duration::from_secs(timeout_secs))
        .user_agent("InternetSpeedIndicator/1.0")
        .build()
}

#[derive(Deserialize)]
struct CloudflareMeta {
    #[serde(default)]
    city: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    colo: String,
}

#[derive(Deserialize)]
struct LibreSpeedServerEntry {
    #[serde(default)]
    name: String,
    #[serde(default)]
    server: String,
    #[serde(rename = "dlURL", default)]
    dl_url: String,
    #[serde(rename = "ulURL", default)]
    ul_url: String,
    #[serde(rename = "pingURL", default)]
    ping_url: String,
    #[serde(rename = "sponsorName", default)]
    sponsor_name: String,
}

fn extract_hostname(url: &str) -> String {
    let stripped = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("//"))
        .unwrap_or(url);
    stripped
        .split('/')
        .next()
        .unwrap_or(stripped)
        .split(':')
        .next()
        .unwrap_or(stripped)
        .to_string()
}

fn join_base_url(base: &str, rel: &str) -> String {
    let normalized_base = if base.starts_with("//") {
        format!("https:{base}")
    } else if !base.starts_with("http://") && !base.starts_with("https://") {
        format!("https://{base}")
    } else {
        base.to_string()
    };
    let b = normalized_base.trim_end_matches('/');
    let r = rel.trim_start_matches('/');
    format!("{b}/{r}")
}

/// Resolve Cloudflare edge PoP city/country from `https://speed.cloudflare.com/meta`.
fn enrich_cloudflare_server(agent: &ureq::Agent, server: &mut SpeedTestServer) {
    if !server.is_cloudflare {
        return;
    }
    if let Ok(resp) = agent.get("https://speed.cloudflare.com/meta").call() {
        if let Ok(meta) = resp.into_json::<CloudflareMeta>() {
            let loc = match (meta.city.trim(), meta.country.trim()) {
                (c, co) if !c.is_empty() && !co.is_empty() => format!("{c}, {co}"),
                (c, _) if !c.is_empty() => c.to_string(),
                (_, co) if !co.is_empty() => co.to_string(),
                _ => "Global Edge".to_string(),
            };
            server.location = if !meta.colo.trim().is_empty() {
                format!("{loc} ({})", meta.colo.trim())
            } else {
                loc
            };
        }
    }
}

/// Fetch real public speed test servers: Cloudflare Global Edge + public LibreSpeed directory,
/// and optionally probe latency to identify the fastest server.
pub fn fetch_server_list() -> Result<Vec<SpeedTestServer>, String> {
    let agent = build_agent(6);
    let mut servers = Vec::new();

    // 1. Cloudflare Global Edge (with real /meta PoP resolution & quick latency probe)
    let mut cf = SpeedTestServer::cloudflare_default();
    enrich_cloudflare_server(&agent, &mut cf);
    if let Ok(rtt) = single_ping_probe(&agent, &cf.ping_url) {
        cf.measured_ping_ms = Some(rtt);
    }
    servers.push(cf);

    // 2. Public LibreSpeed community/ISP directory (zero auth, real endpoints)
    if let Ok(resp) = agent
        .get("https://librespeed.org/backend-servers/servers.php")
        .call()
    {
        if let Ok(entries) = resp.into_json::<Vec<LibreSpeedServerEntry>>() {
            for (idx, e) in entries.into_iter().take(12).enumerate() {
                if e.server.trim().is_empty()
                    || e.dl_url.trim().is_empty()
                    || e.ul_url.trim().is_empty()
                    || e.ping_url.trim().is_empty()
                {
                    continue;
                }
                let hostname = extract_hostname(&e.server);
                let provider = if e.sponsor_name.trim().is_empty() {
                    "LibreSpeed Network".to_string()
                } else {
                    e.sponsor_name.trim().to_string()
                };
                let dl_base = join_base_url(&e.server, &e.dl_url);
                let download_url = if dl_base.contains('?') {
                    format!("{dl_base}&ckSize=20")
                } else {
                    format!("{dl_base}?ckSize=20")
                };
                servers.push(SpeedTestServer {
                    id: format!("librespeed-{idx}-{hostname}"),
                    name: e.name.trim().to_string(),
                    provider,
                    location: e.name.trim().to_string(),
                    hostname,
                    ping_url: join_base_url(&e.server, &e.ping_url),
                    download_url,
                    upload_url: join_base_url(&e.server, &e.ul_url),
                    is_cloudflare: false,
                    measured_ping_ms: None,
                });
            }
        }
    }

    Ok(servers)
}

/// Probe a single HTTP round-trip latency in milliseconds.
fn single_ping_probe(agent: &ureq::Agent, url: &str) -> Result<f64, String> {
    let t0 = Instant::now();
    let resp = agent
        .get(url)
        .set("Cache-Control", "no-store")
        .call()
        .map_err(|e| format!("{e}"))?;
    // Drain any tiny body cleanly so keep-alive connection can be reused
    let mut sink = [0u8; 256];
    let mut reader = resp.into_reader();
    while let Ok(n) = reader.read(&mut sink) {
        if n == 0 {
            break;
        }
    }
    Ok(t0.elapsed().as_secs_f64() * 1000.0)
}

/// Reader wrapper that counts actual transmitted payload bytes into an `AtomicU64`
/// and aborts immediately when `cancel` is set.
struct CountingPayloadReader {
    data: Arc<Vec<u8>>,
    pos: usize,
    counter: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
}

impl Read for CountingPayloadReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let remaining = self.data.len() - self.pos;
        let n = buf.len().min(remaining);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        self.counter.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

/// Run a complete, real internet speed test on a background thread and stream progress
/// events over `tx`. Respects `cancel` at every phase and chunk boundary.
pub fn run_speed_test_worker(
    mut server: SpeedTestServer,
    auto_select_servers: Option<Vec<SpeedTestServer>>,
    cancel: Arc<AtomicBool>,
    tx: mpsc::Sender<SpeedTestEvent>,
) {
    let overall_start = Instant::now();
    let _ = tx.send(SpeedTestEvent::PhaseChanged {
        phase: SpeedTestPhase::Connecting,
        progress: 0.03,
    });

    let agent = build_agent(12);

    // Optional latency-based auto-selection among known servers
    if let Some(candidates) = auto_select_servers {
        let mut best: Option<(f64, SpeedTestServer)> = None;
        for mut cand in candidates.into_iter().take(5) {
            if cancel.load(Ordering::Relaxed) {
                let _ = tx.send(SpeedTestEvent::Cancelled);
                return;
            }
            if let Ok(rtt) = single_ping_probe(&agent, &cand.ping_url) {
                cand.measured_ping_ms = Some(rtt);
                if best.as_ref().map_or(true, |(b_rtt, _)| rtt < *b_rtt) {
                    best = Some((rtt, cand));
                }
            }
        }
        if let Some((_, chosen)) = best {
            server = chosen;
        }
    }

    if cancel.load(Ordering::Relaxed) {
        let _ = tx.send(SpeedTestEvent::Cancelled);
        return;
    }

    // Resolve real Cloudflare edge PoP metadata if using Cloudflare
    enrich_cloudflare_server(&agent, &mut server);
    let _ = tx.send(SpeedTestEvent::ServerResolved {
        server: server.clone(),
    });

    // Warm-up handshake + connectivity check
    if let Err(e) = single_ping_probe(&agent, &server.ping_url) {
        let _ = tx.send(SpeedTestEvent::Error(format!(
            "Unable to reach test server ({}): {e}",
            server.hostname
        )));
        return;
    }

    // Phase 2 & 3: Ping & Jitter (10 real HTTP RTT probes over keep-alive)
    let _ = tx.send(SpeedTestEvent::PhaseChanged {
        phase: SpeedTestPhase::Ping,
        progress: 0.08,
    });

    let mut rtts = Vec::with_capacity(10);
    for i in 0..10 {
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(SpeedTestEvent::Cancelled);
            return;
        }
        if i == 5 {
            let _ = tx.send(SpeedTestEvent::PhaseChanged {
                phase: SpeedTestPhase::Jitter,
                progress: 0.14,
            });
        }
        if let Ok(rtt) = single_ping_probe(&agent, &server.ping_url) {
            rtts.push(rtt);
        }
    }

    if rtts.is_empty() {
        let _ = tx.send(SpeedTestEvent::Error(
            "All latency probes timed out. Check your internet connection.".to_string(),
        ));
        return;
    }

    let (ping_ms, jitter_ms) = compute_ping_and_jitter(&rtts);
    let _ = tx.send(SpeedTestEvent::PingMeasured { ping_ms, jitter_ms });

    // Phase 4: Multi-Stream Download Test (~7 seconds, 1.2s warm-up trim)
    let _ = tx.send(SpeedTestEvent::PhaseChanged {
        phase: SpeedTestPhase::Download,
        progress: 0.20,
    });

    let dl_mbps = match run_download_phase(&server.download_url, &cancel, &tx) {
        Ok(mbps) => mbps,
        Err(e) if e == "cancelled" => {
            let _ = tx.send(SpeedTestEvent::Cancelled);
            return;
        }
        Err(e) => {
            let _ = tx.send(SpeedTestEvent::Error(format!("Download test failed: {e}")));
            return;
        }
    };

    if cancel.load(Ordering::Relaxed) {
        let _ = tx.send(SpeedTestEvent::Cancelled);
        return;
    }

    // Phase 5: Multi-Stream Upload Test (~7 seconds, 1.2s warm-up trim)
    let _ = tx.send(SpeedTestEvent::PhaseChanged {
        phase: SpeedTestPhase::Upload,
        progress: 0.60,
    });

    let ul_mbps = match run_upload_phase(&server.upload_url, &cancel, &tx) {
        Ok(mbps) => mbps,
        Err(e) if e == "cancelled" => {
            let _ = tx.send(SpeedTestEvent::Cancelled);
            return;
        }
        Err(e) => {
            let _ = tx.send(SpeedTestEvent::Error(format!("Upload test failed: {e}")));
            return;
        }
    };

    let duration_secs = overall_start.elapsed().as_secs_f64();
    server.measured_ping_ms = Some(ping_ms);

    let _ = tx.send(SpeedTestEvent::Completed {
        download_mbps: dl_mbps,
        upload_mbps: ul_mbps,
        ping_ms,
        jitter_ms,
        // TCP/HTTP retransmits lost packets at the kernel layer; do not fabricate packet loss
        packet_loss_pct: None,
        duration_secs,
        server,
        timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    });
}

fn run_download_phase(
    url: &str,
    cancel: &Arc<AtomicBool>,
    tx: &mpsc::Sender<SpeedTestEvent>,
) -> Result<f64, String> {
    const STREAMS: usize = 4;
    const TOTAL_DURATION: Duration = Duration::from_millis(7000);
    const WARMUP: Duration = Duration::from_millis(1200);

    let bytes_counter = Arc::new(AtomicU64::new(0));
    let phase_stop = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::with_capacity(STREAMS);

    for _ in 0..STREAMS {
        let url_s = url.to_string();
        let counter = Arc::clone(&bytes_counter);
        let stop = Arc::clone(&phase_stop);
        let canc = Arc::clone(cancel);

        handles.push(std::thread::spawn(move || {
            let agent = build_agent(10);
            let mut buf = vec![0u8; 64 * 1024];
            while !stop.load(Ordering::Relaxed) && !canc.load(Ordering::Relaxed) {
                let Ok(resp) = agent.get(&url_s).set("Cache-Control", "no-store").call() else {
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                };
                let mut reader = resp.into_reader();
                loop {
                    if stop.load(Ordering::Relaxed) || canc.load(Ordering::Relaxed) {
                        break;
                    }
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            counter.fetch_add(n as u64, Ordering::Relaxed);
                        }
                        Err(_) => break,
                    }
                }
            }
        }));
    }

    let start = Instant::now();
    let mut warmup_bytes: Option<(u64, Instant)> = None;
    let mut prev_bytes: u64 = 0;
    let mut prev_time = start;
    let mut smoothed_mbps: f64 = 0.0;

    while start.elapsed() < TOTAL_DURATION {
        if cancel.load(Ordering::Relaxed) {
            phase_stop.store(true, Ordering::Relaxed);
            for h in handles {
                let _ = h.join();
            }
            return Err("cancelled".to_string());
        }
        std::thread::sleep(Duration::from_millis(120));
        let now = Instant::now();
        let cur_bytes = bytes_counter.load(Ordering::Relaxed);

        if warmup_bytes.is_none() && start.elapsed() >= WARMUP {
            warmup_bytes = Some((cur_bytes, now));
        }

        let dt = now.duration_since(prev_time).as_secs_f64();
        let db = cur_bytes.saturating_sub(prev_bytes);
        if dt > 0.02 {
            let inst_mbps = bytes_to_mbps(db, dt);
            smoothed_mbps = if smoothed_mbps == 0.0 {
                inst_mbps
            } else {
                smoothed_mbps * 0.65 + inst_mbps * 0.35
            };
            prev_bytes = cur_bytes;
            prev_time = now;
        }

        let frac = (start.elapsed().as_secs_f32() / TOTAL_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let _ = tx.send(SpeedTestEvent::LiveSpeed {
            phase: SpeedTestPhase::Download,
            mbps: smoothed_mbps,
            progress: 0.20 + frac * 0.38,
        });
    }

    phase_stop.store(true, Ordering::Relaxed);
    let end_time = Instant::now();
    let final_bytes = bytes_counter.load(Ordering::Relaxed);

    for h in handles {
        let _ = h.join();
    }

    if final_bytes == 0 {
        return Err("No payload bytes received from server.".to_string());
    }

    // Compute sustained post-warmup average Mbps
    let final_mbps = if let Some((wb, wt)) = warmup_bytes {
        let measured_bytes = final_bytes.saturating_sub(wb);
        let measured_secs = end_time.duration_since(wt).as_secs_f64();
        if measured_bytes > 0 && measured_secs > 0.5 {
            bytes_to_mbps(measured_bytes, measured_secs)
        } else {
            bytes_to_mbps(final_bytes, end_time.duration_since(start).as_secs_f64())
        }
    } else {
        bytes_to_mbps(final_bytes, end_time.duration_since(start).as_secs_f64())
    };

    Ok(final_mbps)
}

fn run_upload_phase(
    url: &str,
    cancel: &Arc<AtomicBool>,
    tx: &mpsc::Sender<SpeedTestEvent>,
) -> Result<f64, String> {
    const STREAMS: usize = 4;
    const TOTAL_DURATION: Duration = Duration::from_millis(7000);
    const WARMUP: Duration = Duration::from_millis(1200);
    const CHUNK_BYTES: usize = 2 * 1024 * 1024; // 2 MB per POST request

    // Deterministic non-zero payload buffer (shared read-only across streams; minimal RAM)
    let mut raw = vec![0u8; CHUNK_BYTES];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = ((i.wrapping_mul(31).wrapping_add(17)) & 0xFF) as u8;
    }
    let payload = Arc::new(raw);

    let bytes_counter = Arc::new(AtomicU64::new(0));
    let phase_stop = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::with_capacity(STREAMS);

    for _ in 0..STREAMS {
        let url_s = url.to_string();
        let counter = Arc::clone(&bytes_counter);
        let stop = Arc::clone(&phase_stop);
        let canc = Arc::clone(cancel);
        let data = Arc::clone(&payload);

        handles.push(std::thread::spawn(move || {
            let agent = build_agent(10);
            while !stop.load(Ordering::Relaxed) && !canc.load(Ordering::Relaxed) {
                let reader = CountingPayloadReader {
                    data: Arc::clone(&data),
                    pos: 0,
                    counter: Arc::clone(&counter),
                    cancel: Arc::clone(&canc),
                };
                let res = agent
                    .post(&url_s)
                    .set("Content-Type", "application/octet-stream")
                    .set("Content-Length", &CHUNK_BYTES.to_string())
                    .set("Cache-Control", "no-store")
                    .send(reader);
                if res.is_err() {
                    std::thread::sleep(Duration::from_millis(120));
                }
            }
        }));
    }

    let start = Instant::now();
    let mut warmup_bytes: Option<(u64, Instant)> = None;
    let mut prev_bytes: u64 = 0;
    let mut prev_time = start;
    let mut smoothed_mbps: f64 = 0.0;

    while start.elapsed() < TOTAL_DURATION {
        if cancel.load(Ordering::Relaxed) {
            phase_stop.store(true, Ordering::Relaxed);
            for h in handles {
                let _ = h.join();
            }
            return Err("cancelled".to_string());
        }
        std::thread::sleep(Duration::from_millis(120));
        let now = Instant::now();
        let cur_bytes = bytes_counter.load(Ordering::Relaxed);

        if warmup_bytes.is_none() && start.elapsed() >= WARMUP {
            warmup_bytes = Some((cur_bytes, now));
        }

        let dt = now.duration_since(prev_time).as_secs_f64();
        let db = cur_bytes.saturating_sub(prev_bytes);
        if dt > 0.02 {
            let inst_mbps = bytes_to_mbps(db, dt);
            smoothed_mbps = if smoothed_mbps == 0.0 {
                inst_mbps
            } else {
                smoothed_mbps * 0.65 + inst_mbps * 0.35
            };
            prev_bytes = cur_bytes;
            prev_time = now;
        }

        let frac = (start.elapsed().as_secs_f32() / TOTAL_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let _ = tx.send(SpeedTestEvent::LiveSpeed {
            phase: SpeedTestPhase::Upload,
            mbps: smoothed_mbps,
            progress: 0.60 + frac * 0.38,
        });
    }

    phase_stop.store(true, Ordering::Relaxed);
    let end_time = Instant::now();
    let final_bytes = bytes_counter.load(Ordering::Relaxed);

    for h in handles {
        let _ = h.join();
    }

    if final_bytes == 0 {
        return Err("No payload bytes uploaded to server.".to_string());
    }

    let final_mbps = if let Some((wb, wt)) = warmup_bytes {
        let measured_bytes = final_bytes.saturating_sub(wb);
        let measured_secs = end_time.duration_since(wt).as_secs_f64();
        if measured_bytes > 0 && measured_secs > 0.5 {
            bytes_to_mbps(measured_bytes, measured_secs)
        } else {
            bytes_to_mbps(final_bytes, end_time.duration_since(start).as_secs_f64())
        }
    } else {
        bytes_to_mbps(final_bytes, end_time.duration_since(start).as_secs_f64())
    };

    Ok(final_mbps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bytes_to_mbps_formula() {
        // 12,500,000 bytes in 1 second = 100.0 Mbps
        assert!((bytes_to_mbps(12_500_000, 1.0) - 100.0).abs() < 0.001);
        assert_eq!(bytes_to_mbps(0, 1.0), 0.0);
        assert_eq!(bytes_to_mbps(1000, 0.0), 0.0);
    }

    #[test]
    fn test_compute_ping_and_jitter() {
        let (ping, jitter) = compute_ping_and_jitter(&[20.0, 22.0, 18.0, 24.0, 20.0]);
        assert!((ping - 20.0).abs() < 0.01);
        // diffs: |22-20|=2, |18-22|=4, |24-18|=6, |20-24|=4 -> avg = 16/4 = 4.0
        assert!((jitter - 4.0).abs() < 0.01);
    }
}
