use crate::network::adapter::{query_adapters, AdapterInfo};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Instant;

fn debug_counters_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("NETSPEED_DEBUG_COUNTERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

#[derive(Debug, Clone)]
pub struct AdapterCounters {
    pub in_octets: u64,
    pub out_octets: u64,
}

#[derive(Debug, Clone)]
pub struct AdapterDelta {
    pub adapter_id: String,
    pub adapter_name: String,
    pub upload_bytes: u64,
    pub download_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct NetworkSnapshot {
    /// Upload throughput in bytes/sec for the selected adapter(s).
    pub upload_bps: f64,
    /// Download throughput in bytes/sec for the selected adapter(s).
    pub download_bps: f64,
    /// Per-adapter live throughput `(upload_bps, download_bps)` keyed by adapter LUID hex ID.
    pub adapter_speeds: HashMap<String, (f64, f64)>,
    /// Raw byte deltas for each monitored adapter during this sample interval
    /// (filtered by the aggregation policy to avoid double-counting virtual/bridge adapters).
    pub adapter_deltas: Vec<AdapterDelta>,
    /// Current list of detected adapters.
    pub adapters: Vec<AdapterInfo>,
    /// Whether the selected adapter (or any physical adapter) is currently connected.
    pub is_connected: bool,
    /// Primary active adapter name for display.
    pub active_adapter_name: String,
}

pub struct NetworkMonitor {
    prev_counters: HashMap<String, AdapterCounters>,
    last_sample: Option<Instant>,
}

impl NetworkMonitor {
    pub fn new() -> Self {
        let mut monitor = Self {
            prev_counters: HashMap::new(),
            last_sample: None,
        };
        // Seed initial baseline counters so the very first tick never produces a spike.
        let adapters = query_adapters();
        for a in &adapters {
            monitor.prev_counters.insert(
                a.id.clone(),
                AdapterCounters {
                    in_octets: a.in_octets,
                    out_octets: a.out_octets,
                },
            );
        }
        monitor.last_sample = Some(Instant::now());
        monitor
    }

    /// Sample all network interfaces, compute accurate per-adapter byte deltas
    /// (handling counter resets, disconnects, and adapter hot-plug), and return
    /// throughput for the selected adapter (or physical hardware adapters in Auto mode).
    pub fn sample(&mut self, selected_adapter: Option<&str>) -> NetworkSnapshot {
        let now = Instant::now();
        let elapsed_secs = self
            .last_sample
            .map(|t| now.duration_since(t).as_secs_f64())
            .unwrap_or(1.0)
            .max(0.05);
        self.last_sample = Some(now);

        let adapters = query_adapters();
        compute_sample_from_adapters(&mut self.prev_counters, &adapters, selected_adapter, elapsed_secs)
    }
}

/// Pure accounting core: computes independent `InOctets` (download/received) and
/// `OutOctets` (upload/transmitted) deltas per adapter keyed by stable interface LUID.
///
/// Aggregation policy:
/// - If `selected_adapter` is `Some(id)` (non-empty): only that adapter is counted.
/// - If `selected_adapter` is `None` (Auto): only physical hardware adapters (`is_hardware`)
///   are counted when any physical hardware adapter exists/is connected, preventing virtual
///   switches, Wi-Fi Direct hotspots, WSL/Hyper-V bridges, or VPN tunnels from duplicating
///   traffic or mirroring downloaded bytes as outgoing `OutOctets`.
///   Falls back to connected adapters only if zero hardware adapters are present.
pub fn compute_sample_from_adapters(
    prev_counters: &mut HashMap<String, AdapterCounters>,
    adapters: &[AdapterInfo],
    selected_adapter: Option<&str>,
    elapsed_secs: f64,
) -> NetworkSnapshot {
    let dt = elapsed_secs.max(0.05);
    let sel_filter = selected_adapter.filter(|s| !s.is_empty());
    let has_hardware = adapters.iter().any(|a| a.is_hardware);
    let any_hw_connected = adapters.iter().any(|a| a.is_hardware && a.is_connected);
    let debug_log = debug_counters_enabled();

    let mut adapter_deltas = Vec::new();
    let mut adapter_speeds: HashMap<String, (f64, f64)> = HashMap::with_capacity(adapters.len());
    let mut total_up_bytes: u64 = 0;
    let mut total_down_bytes: u64 = 0;
    let mut is_connected = false;
    let mut active_names: Vec<String> = Vec::new();
    let mut seen_ids = Vec::with_capacity(adapters.len());

    for adapter in adapters {
        seen_ids.push(adapter.id.clone());

        // Independent received (InOctets -> download) and transmitted (OutOctets -> upload) deltas.
        let (download_delta, upload_delta) = match prev_counters.get(&adapter.id) {
            Some(prev) => {
                // Rebaseline safely (0 delta) if OS counter decreased after reset/sleep/re-enable.
                let d_in = if adapter.in_octets >= prev.in_octets {
                    adapter.in_octets.saturating_sub(prev.in_octets)
                } else {
                    0
                };
                let d_out = if adapter.out_octets >= prev.out_octets {
                    adapter.out_octets.saturating_sub(prev.out_octets)
                } else {
                    0
                };
                (d_in, d_out)
            }
            None => {
                // Newly appeared interface: establish baseline without a fake spike.
                (0, 0)
            }
        };

        prev_counters.insert(
            adapter.id.clone(),
            AdapterCounters {
                in_octets: adapter.in_octets,
                out_octets: adapter.out_octets,
            },
        );

        let dl_bps = download_delta as f64 / dt;
        let ul_bps = upload_delta as f64 / dt;
        adapter_speeds.insert(adapter.id.clone(), (ul_bps, dl_bps));

        let matches_selection = match sel_filter {
            Some(sel) => adapter.id == sel,
            None => {
                if any_hw_connected || has_hardware {
                    adapter.is_hardware
                } else {
                    adapter.is_connected
                }
            }
        };

        if debug_log && (matches_selection || download_delta > 0 || upload_delta > 0) {
            let dl_mbps = (download_delta as f64 * 8.0) / dt / 1_000_000.0;
            let ul_mbps = (upload_delta as f64 * 8.0) / dt / 1_000_000.0;
            eprintln!(
                "[counter-diag] adapter={} id={} hw={} included={} in={} out={} d_in={} d_out={} dl={:.3}Mbps ul={:.3}Mbps dt={:.3}s",
                adapter.alias,
                adapter.id,
                adapter.is_hardware,
                matches_selection,
                adapter.in_octets,
                adapter.out_octets,
                download_delta,
                upload_delta,
                dl_mbps,
                ul_mbps,
                dt
            );
        }

        if matches_selection {
            if adapter.is_connected {
                is_connected = true;
                active_names.push(adapter.alias.clone());
            }
            total_down_bytes = total_down_bytes.saturating_add(download_delta);
            total_up_bytes = total_up_bytes.saturating_add(upload_delta);

            if upload_delta > 0 || download_delta > 0 {
                adapter_deltas.push(AdapterDelta {
                    adapter_id: adapter.id.clone(),
                    adapter_name: adapter.alias.clone(),
                    upload_bytes: upload_delta,
                    download_bytes: download_delta,
                });
            }
        }
    }

    prev_counters.retain(|id, _| seen_ids.contains(id));

    let active_adapter_name = if let Some(sel) = sel_filter {
        adapters
            .iter()
            .find(|a| a.id == sel)
            .map(|a| a.alias.clone())
            .unwrap_or_else(|| "Disconnected".to_string())
    } else if active_names.is_empty() {
        "Disconnected".to_string()
    } else {
        active_names.join(", ")
    };

    NetworkSnapshot {
        upload_bps: total_up_bytes as f64 / dt,
        download_bps: total_down_bytes as f64 / dt,
        adapter_speeds,
        adapter_deltas,
        adapters: adapters.to_vec(),
        is_connected,
        active_adapter_name,
    }
}

/// Pure helper for unit testing delta calculations with counter resets.
#[allow(dead_code)]
pub fn safe_counter_delta(prev: u64, current: u64) -> u64 {
    current.checked_sub(prev).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::adapter::{AdapterKind, NetworkIpDetails};

    fn make_adapter(
        id: &str,
        alias: &str,
        kind: AdapterKind,
        is_hardware: bool,
        is_connected: bool,
        in_octets: u64,
        out_octets: u64,
    ) -> AdapterInfo {
        AdapterInfo {
            id: id.to_string(),
            alias: alias.to_string(),
            description: alias.to_string(),
            kind,
            is_connected,
            is_hardware,
            link_speed_bps: 100_000_000,
            rx_link_speed_bps: 100_000_000,
            tx_link_speed_bps: 100_000_000,
            in_octets,
            out_octets,
            wifi: None,
            ip_details: NetworkIpDetails::default(),
        }
    }

    #[test]
    fn test_safe_counter_delta() {
        assert_eq!(safe_counter_delta(1000, 2500), 1500);
        assert_eq!(safe_counter_delta(5000, 100), 0); // Counter reset
        assert_eq!(safe_counter_delta(0, 0), 0);
    }

    #[test]
    fn test_scenario_a_download_only() {
        let mut prev = HashMap::new();
        let a0 = vec![make_adapter("wifi0", "Wi-Fi", AdapterKind::WiFi, true, true, 1_000, 500)];
        let _ = compute_sample_from_adapters(&mut prev, &a0, None, 1.0);

        let dl = 10 * 1024 * 1024;
        let ack_ul = 200 * 1024;
        let a1 = vec![make_adapter(
            "wifi0",
            "Wi-Fi",
            AdapterKind::WiFi,
            true,
            true,
            1_000 + dl,
            500 + ack_ul,
        )];
        let snap = compute_sample_from_adapters(&mut prev, &a1, None, 1.0);

        assert_eq!(snap.adapter_deltas.len(), 1);
        assert_eq!(snap.adapter_deltas[0].download_bytes, dl);
        assert_eq!(snap.adapter_deltas[0].upload_bytes, ack_ul);
        assert!((snap.download_bps - dl as f64).abs() < 1e-6);
        assert!((snap.upload_bps - ack_ul as f64).abs() < 1e-6);
    }

    #[test]
    fn test_scenario_b_upload_only() {
        let mut prev = HashMap::new();
        let a0 = vec![make_adapter("wifi0", "Wi-Fi", AdapterKind::WiFi, true, true, 2_000, 3_000)];
        let _ = compute_sample_from_adapters(&mut prev, &a0, None, 1.0);

        let ack_dl = 150 * 1024;
        let ul = 8 * 1024 * 1024;
        let a1 = vec![make_adapter(
            "wifi0",
            "Wi-Fi",
            AdapterKind::WiFi,
            true,
            true,
            2_000 + ack_dl,
            3_000 + ul,
        )];
        let snap = compute_sample_from_adapters(&mut prev, &a1, None, 1.0);

        assert_eq!(snap.adapter_deltas[0].download_bytes, ack_dl);
        assert_eq!(snap.adapter_deltas[0].upload_bytes, ul);
        assert!((snap.download_bps - ack_dl as f64).abs() < 1e-6);
        assert!((snap.upload_bps - ul as f64).abs() < 1e-6);
    }

    #[test]
    fn test_scenario_c_idle_connection() {
        let mut prev = HashMap::new();
        let a0 = vec![make_adapter("wifi0", "Wi-Fi", AdapterKind::WiFi, true, true, 9_000, 4_000)];
        let _ = compute_sample_from_adapters(&mut prev, &a0, None, 1.0);
        let snap = compute_sample_from_adapters(&mut prev, &a0, None, 1.0);

        assert!(snap.adapter_deltas.is_empty());
        assert_eq!(snap.download_bps, 0.0);
        assert_eq!(snap.upload_bps, 0.0);
    }

    #[test]
    fn test_scenario_d_simultaneous_transfer_actual_elapsed() {
        let mut prev = HashMap::new();
        let a0 = vec![make_adapter("eth0", "Ethernet", AdapterKind::Ethernet, true, true, 0, 0)];
        let _ = compute_sample_from_adapters(&mut prev, &a0, None, 1.0);

        let dl = 2_500_000u64;
        let ul = 625_000u64;
        let elapsed = 0.5;
        let a1 = vec![make_adapter("eth0", "Ethernet", AdapterKind::Ethernet, true, true, dl, ul)];
        let snap = compute_sample_from_adapters(&mut prev, &a1, None, elapsed);

        let dl_mbps = (snap.download_bps * 8.0) / 1_000_000.0;
        let ul_mbps = (snap.upload_bps * 8.0) / 1_000_000.0;
        assert!((dl_mbps - 40.0).abs() < 1e-6);
        assert!((ul_mbps - 10.0).abs() < 1e-6);
    }

    #[test]
    fn test_scenario_e_virtual_adapter_excluded_and_switching() {
        let mut prev = HashMap::new();
        let initial = vec![
            make_adapter("wifi0", "Wi-Fi", AdapterKind::WiFi, true, true, 1000, 100),
            // Virtual bridge / hotspot forwarding Wi-Fi downloads out its OutOctets
            make_adapter("veth0", "vEthernet (WSL)", AdapterKind::Ethernet, false, true, 50, 1000),
            make_adapter("eth0", "Ethernet", AdapterKind::Ethernet, true, false, 0, 0),
        ];
        let _ = compute_sample_from_adapters(&mut prev, &initial, None, 1.0);

        let next = vec![
            make_adapter("wifi0", "Wi-Fi", AdapterKind::WiFi, true, true, 1000 + 5_000_000, 100 + 100_000),
            make_adapter("veth0", "vEthernet (WSL)", AdapterKind::Ethernet, false, true, 50, 1000 + 5_000_000),
            make_adapter("eth0", "Ethernet", AdapterKind::Ethernet, true, false, 0, 0),
        ];
        let snap = compute_sample_from_adapters(&mut prev, &next, None, 1.0);

        // Only physical Wi-Fi counted in Auto mode; virtual OutOctets NOT added to Upload!
        assert_eq!(snap.adapter_deltas.len(), 1);
        assert_eq!(snap.adapter_deltas[0].adapter_id, "wifi0");
        assert_eq!(snap.adapter_deltas[0].download_bytes, 5_000_000);
        assert_eq!(snap.adapter_deltas[0].upload_bytes, 100_000);

        // Switch to Ethernet cleanly without duplicating Wi-Fi traffic
        let switched = vec![
            make_adapter("wifi0", "Wi-Fi", AdapterKind::WiFi, true, false, 1000 + 5_000_000, 100 + 100_000),
            make_adapter("veth0", "vEthernet (WSL)", AdapterKind::Ethernet, false, true, 50, 1000 + 5_000_000),
            make_adapter("eth0", "Ethernet", AdapterKind::Ethernet, true, true, 2_000_000, 500_000),
        ];
        let snap2 = compute_sample_from_adapters(&mut prev, &switched, None, 1.0);
        assert_eq!(snap2.adapter_deltas.len(), 1);
        assert_eq!(snap2.adapter_deltas[0].adapter_id, "eth0");
        assert_eq!(snap2.adapter_deltas[0].download_bytes, 2_000_000);
        assert_eq!(snap2.adapter_deltas[0].upload_bytes, 500_000);

        // Explicitly selecting the virtual adapter still measures it accurately
        let explicit_v = vec![
            make_adapter("veth0", "vEthernet (WSL)", AdapterKind::Ethernet, false, true, 50 + 4096, 1000 + 5_000_000 + 8192),
        ];
        let snap3 = compute_sample_from_adapters(&mut prev, &explicit_v, Some("veth0"), 1.0);
        assert_eq!(snap3.adapter_deltas.len(), 1);
        assert_eq!(snap3.adapter_deltas[0].download_bytes, 4096);
        assert_eq!(snap3.adapter_deltas[0].upload_bytes, 8192);
    }

    #[test]
    fn test_scenario_f_restart_and_counter_reset() {
        let mut prev = HashMap::new();
        // First sample after restart/re-appearance must produce zero delta
        let a0 = vec![make_adapter("wifi0", "Wi-Fi", AdapterKind::WiFi, true, true, 900_000_000, 50_000_000)];
        let s0 = compute_sample_from_adapters(&mut prev, &a0, None, 1.0);
        assert!(s0.adapter_deltas.is_empty());

        // Counter reset (OS dropped counters lower than previous) must rebaseline to 0 delta
        let a_reset = vec![make_adapter("wifi0", "Wi-Fi", AdapterKind::WiFi, true, true, 1000, 500)];
        let s_reset = compute_sample_from_adapters(&mut prev, &a_reset, None, 1.0);
        assert!(s_reset.adapter_deltas.is_empty());
        assert_eq!(s_reset.download_bps, 0.0);
        assert_eq!(s_reset.upload_bps, 0.0);

        // Next sample measures accurately from the new baseline
        let a_next = vec![make_adapter("wifi0", "Wi-Fi", AdapterKind::WiFi, true, true, 1000 + 2048, 500 + 512)];
        let s_next = compute_sample_from_adapters(&mut prev, &a_next, None, 1.0);
        assert_eq!(s_next.adapter_deltas[0].download_bytes, 2048);
        assert_eq!(s_next.adapter_deltas[0].upload_bytes, 512);
    }
}
