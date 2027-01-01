use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    Minimal,
    Dark,
    Light,
    Colorful,
    Custom,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 5] = [
        ThemePreset::Minimal,
        ThemePreset::Dark,
        ThemePreset::Light,
        ThemePreset::Colorful,
        ThemePreset::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::Minimal => "Minimal",
            ThemePreset::Dark => "Dark",
            ThemePreset::Light => "Light",
            ThemePreset::Colorful => "Colorful",
            ThemePreset::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontWeight {
    Regular,
    Medium,
    Bold,
}

impl FontWeight {
    pub const ALL: [FontWeight; 3] = [FontWeight::Regular, FontWeight::Medium, FontWeight::Bold];

    pub fn label(self) -> &'static str {
        match self {
            FontWeight::Regular => "Regular",
            FontWeight::Medium => "Medium",
            FontWeight::Bold => "Bold",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HorizontalAlign {
    Left,
    Center,
    Right,
}

impl HorizontalAlign {
    pub const ALL: [HorizontalAlign; 3] = [
        HorizontalAlign::Left,
        HorizontalAlign::Center,
        HorizontalAlign::Right,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HorizontalAlign::Left => "Left",
            HorizontalAlign::Center => "Center",
            HorizontalAlign::Right => "Right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerticalAlign {
    Top,
    Center,
    Bottom,
}

impl VerticalAlign {
    pub const ALL: [VerticalAlign; 3] = [
        VerticalAlign::Top,
        VerticalAlign::Center,
        VerticalAlign::Bottom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VerticalAlign::Top => "Top",
            VerticalAlign::Center => "Center",
            VerticalAlign::Bottom => "Bottom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArrowStyle {
    Classic,   // ↑ ↓
    Triangles, // ▲ ▼
    Outline,   // ⇧ ⇩
    Bold,      // ⬆ ⬇
    Letters,   // U: D:
    Custom,
}

impl ArrowStyle {
    pub const ALL: [ArrowStyle; 6] = [
        ArrowStyle::Classic,
        ArrowStyle::Triangles,
        ArrowStyle::Outline,
        ArrowStyle::Bold,
        ArrowStyle::Letters,
        ArrowStyle::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ArrowStyle::Classic => "Classic (↑ / ↓)",
            ArrowStyle::Triangles => "Triangles (▲ / ▼)",
            ArrowStyle::Outline => "Outline (⇧ / ⇩)",
            ArrowStyle::Bold => "Bold (⬆ / ⬇)",
            ArrowStyle::Letters => "Letters (U: / D:)",
            ArrowStyle::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeedUnit {
    AutoBytes, // B/s, KB/s, MB/s, GB/s
    AutoBits,  // bps, Kbps, Mbps, Gbps
    KBps,
    MBps,
    Kbps,
    Mbps,
}

impl SpeedUnit {
    pub const ALL: [SpeedUnit; 6] = [
        SpeedUnit::AutoBytes,
        SpeedUnit::AutoBits,
        SpeedUnit::KBps,
        SpeedUnit::MBps,
        SpeedUnit::Kbps,
        SpeedUnit::Mbps,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SpeedUnit::AutoBytes => "Auto (B/s – GB/s)",
            SpeedUnit::AutoBits => "Auto (bps – Gbps)",
            SpeedUnit::KBps => "Fixed KB/s",
            SpeedUnit::MBps => "Fixed MB/s",
            SpeedUnit::Kbps => "Fixed Kbps",
            SpeedUnit::Mbps => "Fixed Mbps",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub theme: ThemePreset,
    pub font_family: String,
    pub font_size: f32,
    pub font_weight: FontWeight,
    pub upload_color: [u8; 4],
    pub download_color: [u8; 4],
    pub upload_arrow_color: [u8; 4],
    pub download_arrow_color: [u8; 4],
    pub background_color: [u8; 4],
    pub line_spacing: f32,
    pub horizontal_align: HorizontalAlign,
    pub vertical_align: VerticalAlign,
    pub width: i32,
    pub height: i32,
    pub arrow_style: ArrowStyle,
    pub custom_upload_arrow: String,
    pub custom_download_arrow: String,
    pub decimal_places: u8,
    pub speed_unit: SpeedUnit,
    pub overall_opacity: f32,
    pub corner_radius: f32,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self::preset(ThemePreset::Minimal)
    }
}

impl AppearanceConfig {
    pub fn preset(theme: ThemePreset) -> Self {
        match theme {
            ThemePreset::Minimal => Self {
                theme: ThemePreset::Minimal,
                font_family: "Segoe UI".to_string(),
                font_size: 12.0,
                font_weight: FontWeight::Regular,
                upload_color: [255, 255, 255, 255],
                download_color: [255, 255, 255, 255],
                upload_arrow_color: [255, 255, 255, 255],
                download_arrow_color: [255, 255, 255, 255],
                background_color: [24, 24, 28, 0],
                line_spacing: 0.0,
                horizontal_align: HorizontalAlign::Left,
                vertical_align: VerticalAlign::Center,
                width: 96,
                height: 40,
                arrow_style: ArrowStyle::Classic,
                custom_upload_arrow: "↑".to_string(),
                custom_download_arrow: "↓".to_string(),
                decimal_places: 1,
                speed_unit: SpeedUnit::AutoBytes,
                overall_opacity: 1.0,
                corner_radius: 4.0,
            },
            ThemePreset::Dark => Self {
                theme: ThemePreset::Dark,
                font_family: "Segoe UI".to_string(),
                font_size: 12.0,
                font_weight: FontWeight::Medium,
                upload_color: [226, 232, 240, 255],
                download_color: [248, 250, 252, 255],
                upload_arrow_color: [56, 189, 248, 255],
                download_arrow_color: [74, 222, 128, 255],
                background_color: [18, 18, 22, 220],
                line_spacing: 1.0,
                horizontal_align: HorizontalAlign::Left,
                vertical_align: VerticalAlign::Center,
                width: 100,
                height: 40,
                arrow_style: ArrowStyle::Classic,
                custom_upload_arrow: "↑".to_string(),
                custom_download_arrow: "↓".to_string(),
                decimal_places: 1,
                speed_unit: SpeedUnit::AutoBytes,
                overall_opacity: 1.0,
                corner_radius: 6.0,
            },
            ThemePreset::Light => Self {
                theme: ThemePreset::Light,
                font_family: "Segoe UI".to_string(),
                font_size: 12.0,
                font_weight: FontWeight::Medium,
                upload_color: [30, 41, 59, 255],
                download_color: [15, 23, 42, 255],
                upload_arrow_color: [2, 132, 199, 255],
                download_arrow_color: [22, 163, 74, 255],
                background_color: [248, 250, 252, 230],
                line_spacing: 1.0,
                horizontal_align: HorizontalAlign::Left,
                vertical_align: VerticalAlign::Center,
                width: 100,
                height: 40,
                arrow_style: ArrowStyle::Classic,
                custom_upload_arrow: "↑".to_string(),
                custom_download_arrow: "↓".to_string(),
                decimal_places: 1,
                speed_unit: SpeedUnit::AutoBytes,
                overall_opacity: 1.0,
                corner_radius: 6.0,
            },
            ThemePreset::Colorful => Self {
                theme: ThemePreset::Colorful,
                font_family: "Segoe UI".to_string(),
                font_size: 12.0,
                font_weight: FontWeight::Bold,
                upload_color: [125, 211, 252, 255],
                download_color: [134, 239, 172, 255],
                upload_arrow_color: [244, 114, 182, 255],
                download_arrow_color: [52, 211, 153, 255],
                background_color: [24, 24, 37, 200],
                line_spacing: 1.0,
                horizontal_align: HorizontalAlign::Left,
                vertical_align: VerticalAlign::Center,
                width: 104,
                height: 40,
                arrow_style: ArrowStyle::Triangles,
                custom_upload_arrow: "▲".to_string(),
                custom_download_arrow: "▼".to_string(),
                decimal_places: 1,
                speed_unit: SpeedUnit::AutoBytes,
                overall_opacity: 1.0,
                corner_radius: 8.0,
            },
            ThemePreset::Custom => Self {
                theme: ThemePreset::Custom,
                ..Self::preset(ThemePreset::Dark)
            },
        }
    }

    pub fn apply_preset(&mut self, theme: ThemePreset) {
        if theme == ThemePreset::Custom {
            self.theme = ThemePreset::Custom;
            return;
        }
        let p = Self::preset(theme);
        self.theme = theme;
        self.upload_color = p.upload_color;
        self.download_color = p.download_color;
        self.upload_arrow_color = p.upload_arrow_color;
        self.download_arrow_color = p.download_arrow_color;
        self.background_color = p.background_color;
        self.font_weight = p.font_weight;
        self.arrow_style = p.arrow_style;
        self.corner_radius = p.corner_radius;
    }

    pub fn arrows(&self) -> (&str, &str) {
        match self.arrow_style {
            ArrowStyle::Classic => ("↑", "↓"),
            ArrowStyle::Triangles => ("▲", "▼"),
            ArrowStyle::Outline => ("⇧", "⇩"),
            ArrowStyle::Bold => ("⬆", "⬇"),
            ArrowStyle::Letters => ("U:", "D:"),
            ArrowStyle::Custom => (
                self.custom_upload_arrow.as_str(),
                self.custom_download_arrow.as_str(),
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedColorTier {
    pub label: String,
    /// Upper bound in bytes/sec. `None` means unbounded (highest tier).
    pub max_bytes_per_sec: Option<u64>,
    pub color: [u8; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DynamicColorConfig {
    pub enabled: bool,
    pub apply_to_arrows: bool,
    pub apply_to_text: bool,
    pub tiers: Vec<SpeedColorTier>,
}

impl Default for DynamicColorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            apply_to_arrows: true,
            apply_to_text: true,
            tiers: vec![
                SpeedColorTier {
                    label: "Low (0 – 100 KB/s)".to_string(),
                    max_bytes_per_sec: Some(100 * 1024),
                    color: [74, 222, 128, 255], // Green
                },
                SpeedColorTier {
                    label: "Medium (100 KB/s – 1 MB/s)".to_string(),
                    max_bytes_per_sec: Some(1024 * 1024),
                    color: [250, 204, 21, 255], // Yellow
                },
                SpeedColorTier {
                    label: "High (1 – 5 MB/s)".to_string(),
                    max_bytes_per_sec: Some(5 * 1024 * 1024),
                    color: [251, 146, 60, 255], // Orange
                },
                SpeedColorTier {
                    label: "Very High (> 5 MB/s)".to_string(),
                    max_bytes_per_sec: None,
                    color: [248, 113, 113, 255], // Red
                },
            ],
        }
    }
}

impl DynamicColorConfig {
    pub fn color_for_speed(&self, bytes_per_sec: f64) -> Option<[u8; 4]> {
        if !self.enabled || self.tiers.is_empty() {
            return None;
        }
        let speed = bytes_per_sec.max(0.0);
        for tier in &self.tiers {
            match tier.max_bytes_per_sec {
                Some(limit) if speed < limit as f64 => return Some(tier.color),
                None => return Some(tier.color),
                _ => continue,
            }
        }
        self.tiers.last().map(|t| t.color)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkConfig {
    /// `None` means monitor all active physical adapters combined.
    pub selected_adapter: Option<String>,
    pub update_interval_ms: u64,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            selected_adapter: None,
            update_interval_ms: 1000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    pub visible: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub locked: bool,
    pub always_on_top: bool,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            visible: true,
            x: None,
            y: None,
            locked: false,
            always_on_top: true,
        }
    }
}

pub const HISTORY_CHART_MIN_HEIGHT: f32 = 120.0;
pub const HISTORY_CHART_MAX_HEIGHT: f32 = 650.0;
pub const HISTORY_CHART_DEFAULT_HEIGHT: f32 = 200.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub start_with_windows: bool,
    pub flush_interval_secs: u64,
    pub ui_font_family: String,
    pub history_chart_height: f32,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            start_with_windows: false,
            flush_interval_secs: 10,
            ui_font_family: "Segoe UI".to_string(),
            history_chart_height: HISTORY_CHART_DEFAULT_HEIGHT,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppConfig {
    pub appearance: AppearanceConfig,
    pub dynamic_colors: DynamicColorConfig,
    pub network: NetworkConfig,
    pub overlay: OverlayConfig,
    pub general: GeneralConfig,
}

impl AppConfig {
    pub fn data_dir() -> PathBuf {
        if let Some(proj) = ProjectDirs::from("com", "NetSpeedMonitor", "NetSpeedMonitor") {
            let dir = proj.config_dir().to_path_buf();
            let _ = fs::create_dir_all(&dir);
            return dir;
        }
        let fallback = PathBuf::from(".");
        fallback
    }

    pub fn config_path() -> PathBuf {
        Self::data_dir().join("config.toml")
    }

    pub fn db_path() -> PathBuf {
        Self::data_dir().join("usage.db")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = toml::from_str::<AppConfig>(&text) {
                cfg.general.history_chart_height = cfg
                    .general
                    .history_chart_height
                    .clamp(HISTORY_CHART_MIN_HEIGHT, HISTORY_CHART_MAX_HEIGHT);
                return cfg;
            }
        }
        let cfg = Self::default();
        let _ = cfg.save();
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
        }
        let content = toml::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        // Atomic write via temp file to avoid partial reads by the other process
        let tmp_path = path.with_extension("toml.tmp");
        fs::write(&tmp_path, content).map_err(|e| format!("Failed to write temp config: {e}"))?;
        fs::rename(&tmp_path, &path).or_else(|_| {
            // Fallback on Windows if rename over existing fails due to brief lock
            fs::copy(&tmp_path, &path).map(|_| ())
        }).map_err(|e| format!("Failed to commit config: {e}"))?;
        let _ = fs::remove_file(&tmp_path);
        Ok(())
    }

    /// Resolve the effective RGBA colors for upload and download (arrow, text).
    pub fn resolve_line_colors(
        &self,
        upload_bps: f64,
        download_bps: f64,
    ) -> ([u8; 4], [u8; 4], [u8; 4], [u8; 4]) {
        let up_dyn = self.dynamic_colors.color_for_speed(upload_bps);
        let down_dyn = self.dynamic_colors.color_for_speed(download_bps);

        let up_arrow = match (up_dyn, self.dynamic_colors.apply_to_arrows) {
            (Some(c), true) => c,
            _ => self.appearance.upload_arrow_color,
        };
        let up_text = match (up_dyn, self.dynamic_colors.apply_to_text) {
            (Some(c), true) => c,
            _ => self.appearance.upload_color,
        };
        let down_arrow = match (down_dyn, self.dynamic_colors.apply_to_arrows) {
            (Some(c), true) => c,
            _ => self.appearance.download_arrow_color,
        };
        let down_text = match (down_dyn, self.dynamic_colors.apply_to_text) {
            (Some(c), true) => c,
            _ => self.appearance.download_color,
        };

        (up_arrow, up_text, down_arrow, down_text)
    }
}

/// Format network throughput from bytes/sec according to user preferences.
pub fn format_speed(bytes_per_sec: f64, unit: SpeedUnit, decimals: u8) -> String {
    let bps = bytes_per_sec.max(0.0);
    let prec = decimals.min(2) as usize;

    match unit {
        SpeedUnit::AutoBytes => {
            const KB: f64 = 1024.0;
            const MB: f64 = 1024.0 * 1024.0;
            const GB: f64 = 1024.0 * 1024.0 * 1024.0;

            if bps >= GB {
                format!("{:.*} GB/s", prec, bps / GB)
            } else if bps >= MB {
                format!("{:.*} MB/s", prec, bps / MB)
            } else if bps >= KB {
                format!("{:.*} KB/s", prec, bps / KB)
            } else {
                format!("{:.0} B/s", bps)
            }
        }
        SpeedUnit::AutoBits => {
            let bits = bps * 8.0;
            const KBIT: f64 = 1000.0;
            const MBIT: f64 = 1_000_000.0;
            const GBIT: f64 = 1_000_000_000.0;

            if bits >= GBIT {
                format!("{:.*} Gbps", prec, bits / GBIT)
            } else if bits >= MBIT {
                format!("{:.*} Mbps", prec, bits / MBIT)
            } else if bits >= KBIT {
                format!("{:.*} Kbps", prec, bits / KBIT)
            } else {
                format!("{:.0} bps", bits)
            }
        }
        SpeedUnit::KBps => format!("{:.*} KB/s", prec, bps / 1024.0),
        SpeedUnit::MBps => format!("{:.*} MB/s", prec, bps / (1024.0 * 1024.0)),
        SpeedUnit::Kbps => format!("{:.*} Kbps", prec, (bps * 8.0) / 1000.0),
        SpeedUnit::Mbps => format!("{:.*} Mbps", prec, (bps * 8.0) / 1_000_000.0),
    }
}

/// Format cumulative data volume in bytes to human-readable units.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const TB: f64 = 1024.0 * 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_speed_auto_bytes() {
        assert_eq!(format_speed(0.0, SpeedUnit::AutoBytes, 1), "0 B/s");
        assert_eq!(format_speed(512.0, SpeedUnit::AutoBytes, 1), "512 B/s");
        assert_eq!(format_speed(1536.0, SpeedUnit::AutoBytes, 1), "1.5 KB/s");
        assert_eq!(
            format_speed(2.5 * 1024.0 * 1024.0, SpeedUnit::AutoBytes, 2),
            "2.50 MB/s"
        );
        assert_eq!(
            format_speed(1.25 * 1024.0 * 1024.0 * 1024.0, SpeedUnit::AutoBytes, 2),
            "1.25 GB/s"
        );
    }

    #[test]
    fn test_format_speed_auto_bits() {
        assert_eq!(format_speed(150.0, SpeedUnit::AutoBits, 1), "1.2 Kbps");
        assert_eq!(format_speed(1_250_000.0, SpeedUnit::AutoBits, 1), "10.0 Mbps");
    }

    #[test]
    fn test_dynamic_color_tiers() {
        let mut cfg = DynamicColorConfig::default();
        cfg.enabled = true;
        assert_eq!(cfg.color_for_speed(0.0), Some([74, 222, 128, 255]));
        assert_eq!(cfg.color_for_speed(50.0 * 1024.0), Some([74, 222, 128, 255]));
        assert_eq!(cfg.color_for_speed(500.0 * 1024.0), Some([250, 204, 21, 255]));
        assert_eq!(
            cfg.color_for_speed(2.0 * 1024.0 * 1024.0),
            Some([251, 146, 60, 255])
        );
        assert_eq!(
            cfg.color_for_speed(10.0 * 1024.0 * 1024.0),
            Some([248, 113, 113, 255])
        );
    }

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1024 * 1024 * 5), "5.00 MB");
    }

    #[test]
    fn test_history_chart_height_toml_roundtrip_and_default() {
        // Older config without history_chart_height falls back to default
        let old_toml = "[general]\nui_font_family = \"Segoe UI\"\n";
        let parsed_old: AppConfig = toml::from_str(old_toml).expect("parse old config");
        assert_eq!(
            parsed_old.general.history_chart_height,
            HISTORY_CHART_DEFAULT_HEIGHT
        );

        // Round-trip a custom height
        let mut cfg = AppConfig::default();
        cfg.general.history_chart_height = 342.5;
        let serialized = toml::to_string_pretty(&cfg).expect("serialize config");
        let parsed: AppConfig = toml::from_str(&serialized).expect("deserialize config");
        assert_eq!(parsed.general.history_chart_height, 342.5);
    }
}
