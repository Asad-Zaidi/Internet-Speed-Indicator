use crate::network::adapter::{query_adapters, AdapterInfo};
use std::collections::HashMap;
use std::time::Instant;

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
    /// Raw byte deltas for each active adapter during this sample interval
    /// (used for accurate persistent SQLite tracking without double-counting).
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
        // Seed initial baseline counters so the very first tick has accurate deltas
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
    /// throughput for the selected adapter (or all connected physical adapters).
    pub fn sample(&mut self, selected_adapter: Option<&str>) -> NetworkSnapshot {
        let now = Instant::now();
        let elapsed_secs = self
            .last_sample
            .map(|t| now.duration_since(t).as_secs_f64())
            .unwrap_or(1.0)
            .max(0.05);
        self.last_sample = Some(now);

        let adapters = query_adapters();
        let mut adapter_deltas = Vec::new();
        let mut adapter_speeds: HashMap<String, (f64, f64)> = HashMap::with_capacity(adapters.len());
        let mut total_up_bytes: u64 = 0;
        let mut total_down_bytes: u64 = 0;
        let mut is_connected = false;
        let mut active_names: Vec<String> = Vec::new();

        // Track which adapter IDs are still present so removed adapters don't leak memory
        let mut seen_ids = Vec::with_capacity(adapters.len());

        for adapter in &adapters {
            seen_ids.push(adapter.id.clone());

            let (delta_up, delta_down) = match self.prev_counters.get(&adapter.id) {
                Some(prev) => {
                    // Guard against counter resets (e.g., adapter disable/enable or sleep/resume)
                    let d_in = if adapter.in_octets >= prev.in_octets {
                        adapter.in_octets - prev.in_octets
                    } else {
                        0
                    };
                    let d_out = if adapter.out_octets >= prev.out_octets {
                        adapter.out_octets - prev.out_octets
                    } else {
                        0
                    };
                    (d_out, d_in)
                }
                None => {
                    // Newly appeared interface: establish baseline without a fake spike
                    (0, 0)
                }
            };

            self.prev_counters.insert(
                adapter.id.clone(),
                AdapterCounters {
                    in_octets: adapter.in_octets,
                    out_octets: adapter.out_octets,
                },
            );

            adapter_speeds.insert(
                adapter.id.clone(),
                (
                    delta_up as f64 / elapsed_secs,
                    delta_down as f64 / elapsed_secs,
                ),
            );

            if delta_up > 0 || delta_down > 0 {
                adapter_deltas.push(AdapterDelta {
                    adapter_id: adapter.id.clone(),
                    adapter_name: adapter.alias.clone(),
                    upload_bytes: delta_up,
                    download_bytes: delta_down,
                });
            }

            let matches_selection = match selected_adapter {
                Some(sel) if !sel.is_empty() => adapter.id == sel,
                _ => adapter.is_hardware || adapter.is_connected,
            };

            if matches_selection {
                if adapter.is_connected {
                    is_connected = true;
                    active_names.push(adapter.alias.clone());
                }
                total_up_bytes = total_up_bytes.saturating_add(delta_up);
                total_down_bytes = total_down_bytes.saturating_add(delta_down);
            }
        }

        self.prev_counters.retain(|id, _| seen_ids.contains(id));

        let active_adapter_name = if let Some(sel) = selected_adapter.filter(|s| !s.is_empty()) {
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
            upload_bps: total_up_bytes as f64 / elapsed_secs,
            download_bps: total_down_bytes as f64 / elapsed_secs,
            adapter_speeds,
            adapter_deltas,
            adapters,
            is_connected,
            active_adapter_name,
        }
    }
}

/// Pure helper for unit testing delta calculations with counter resets.
pub fn safe_counter_delta(prev: u64, current: u64) -> u64 {
    current.checked_sub(prev).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_safe_counter_delta() {
        assert_eq!(safe_counter_delta(1000, 2500), 1500);
        assert_eq!(safe_counter_delta(5000, 100), 0); // Counter reset
        assert_eq!(safe_counter_delta(0, 0), 0);
    }
}
