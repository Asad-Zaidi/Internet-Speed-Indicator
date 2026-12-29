use crate::network::wifi::{guid_to_key, WifiGeneration};
use crate::system::to_wide;
use chrono::Local;
use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    BOOL, ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS, HANDLE,
};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetAdaptersAddresses, GetIfTable2, GetIpForwardTable2,
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_INCLUDE_PREFIX, IF_TYPE_ETHERNET_CSMACD,
    IF_TYPE_IEEE80211, IF_TYPE_PPP, IF_TYPE_PROP_VIRTUAL, IF_TYPE_SOFTWARE_LOOPBACK,
    IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2, MIB_IF_TABLE2,
    MIB_IPFORWARD_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::{
    IfOperStatusDormant, IfOperStatusDown, IfOperStatusLowerLayerDown, IfOperStatusNotPresent,
    IfOperStatusTesting, IfOperStatusUp, MediaConnectStateConnected,
    MediaConnectStateDisconnected,
};
use windows::Win32::NetworkManagement::WiFi::{
    WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList,
    WlanGetNetworkBssList, WlanOpenHandle, WlanQueryInterface, WlanRegisterNotification,
    WlanScan, dot11_BSS_type_any, dot11_phy_type_dsss, dot11_phy_type_eht, dot11_phy_type_erp,
    dot11_phy_type_fhss, dot11_phy_type_he, dot11_phy_type_hrdsss, dot11_phy_type_ht,
    dot11_phy_type_irbaseband, dot11_phy_type_ofdm, dot11_phy_type_vht,
    dot11_radio_state_off, dot11_radio_state_on, wlan_interface_state_connected,
    wlan_intf_opcode_channel_number, wlan_intf_opcode_current_connection,
    wlan_intf_opcode_radio_state, wlan_notification_acm_scan_complete,
    wlan_notification_acm_scan_fail, DOT11_AUTH_ALGO_80211_OPEN,
    DOT11_AUTH_ALGO_80211_SHARED_KEY, DOT11_AUTH_ALGO_RSNA, DOT11_AUTH_ALGO_RSNA_PSK,
    DOT11_AUTH_ALGO_WPA, DOT11_AUTH_ALGO_WPA3, DOT11_AUTH_ALGO_WPA3_ENT,
    DOT11_AUTH_ALGO_WPA3_ENT_192, DOT11_AUTH_ALGO_WPA3_SAE, DOT11_AUTH_ALGO_WPA_NONE,
    DOT11_AUTH_ALGO_WPA_PSK, DOT11_AUTH_ALGORITHM, DOT11_CIPHER_ALGO_BIP,
    DOT11_CIPHER_ALGO_CCMP, DOT11_CIPHER_ALGO_GCMP, DOT11_CIPHER_ALGO_GCMP_256,
    DOT11_CIPHER_ALGO_NONE, DOT11_CIPHER_ALGO_TKIP, DOT11_CIPHER_ALGO_WEP,
    DOT11_CIPHER_ALGO_WEP104, DOT11_CIPHER_ALGO_WEP40, DOT11_CIPHER_ALGORITHM,
    DOT11_PHY_TYPE, L2_NOTIFICATION_DATA, WLAN_AVAILABLE_NETWORK_CONNECTED,
    WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_AVAILABLE_NETWORK_LIST, WLAN_BSS_ENTRY,
    WLAN_BSS_LIST, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST,
    WLAN_NOTIFICATION_SOURCE_ACM, WLAN_NOTIFICATION_SOURCE_NONE, WLAN_RADIO_STATE,
};
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE,
    KEY_READ, REG_SZ, REG_VALUE_TYPE,
};

/// RAII guard for Windows WLAN client handles so handles are always released cleanly.
struct WlanHandleGuard(HANDLE);

impl Drop for WlanHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = WlanCloseHandle(self.0, None);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiBand {
    Band24Ghz,
    Band5Ghz,
    Band6Ghz,
    Unknown,
}

impl WifiBand {
    pub fn label(self) -> &'static str {
        match self {
            WifiBand::Band24Ghz => "2.4 GHz",
            WifiBand::Band5Ghz => "5 GHz",
            WifiBand::Band6Ghz => "6 GHz",
            WifiBand::Unknown => "Not Available",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalQualityTier {
    Excellent,
    Good,
    Fair,
    Weak,
}

impl SignalQualityTier {
    pub fn from_percent(pct: u32) -> Self {
        if pct >= 80 {
            SignalQualityTier::Excellent
        } else if pct >= 60 {
            SignalQualityTier::Good
        } else if pct >= 40 {
            SignalQualityTier::Fair
        } else {
            SignalQualityTier::Weak
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SignalQualityTier::Excellent => "Excellent",
            SignalQualityTier::Good => "Good",
            SignalQualityTier::Fair => "Fair",
            SignalQualityTier::Weak => "Weak",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionType {
    WiFi,
    Ethernet,
    Other,
    Disconnected,
}

impl ConnectionType {
    pub fn label(self) -> &'static str {
        match self {
            ConnectionType::WiFi => "Wi-Fi",
            ConnectionType::Ethernet => "Ethernet",
            ConnectionType::Other => "Other",
            ConnectionType::Disconnected => "Disconnected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterCategory {
    WiFi,
    Ethernet,
    Bluetooth,
    Vpn,
    HyperV,
    Virtual,
    Other,
}

impl AdapterCategory {
    pub fn label(self) -> &'static str {
        match self {
            AdapterCategory::WiFi => "Wi-Fi",
            AdapterCategory::Ethernet => "Ethernet",
            AdapterCategory::Bluetooth => "Bluetooth",
            AdapterCategory::Vpn => "VPN",
            AdapterCategory::HyperV => "Hyper-V",
            AdapterCategory::Virtual => "Virtual",
            AdapterCategory::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WlanHardwareStatus {
    Ready,
    NoWirelessAdapter,
    AdapterDisabled,
    ServiceUnavailable(String),
    PermissionDenied(String),
}

#[derive(Debug, Clone)]
pub struct ConnectedNetworkInfo {
    pub is_connected: bool,
    pub status_label: String,
    pub connection_type: ConnectionType,
    pub adapter_id: Option<String>,
    pub adapter_name: String,
    pub adapter_description: String,

    // Wi-Fi specific fields (None => Not Applicable on Ethernet, or Not Available if unreported)
    pub ssid: Option<String>,
    pub bssid: Option<String>,
    pub signal_percent: Option<u32>,
    pub rssi_dbm: Option<i32>,
    pub signal_quality: Option<SignalQualityTier>,
    pub frequency_mhz: Option<u32>,
    pub band: Option<WifiBand>,
    pub channel: Option<u32>,
    pub radio_type: Option<String>,
    pub wifi_generation: Option<WifiGeneration>,
    pub channel_width_mhz: Option<u32>,
    pub security_type: Option<String>,
    pub auth_method: Option<String>,
    pub encryption_cipher: Option<String>,

    // Link speed (distinct from actual internet throughput)
    pub rx_link_speed_bps: u64,
    pub tx_link_speed_bps: u64,

    // IP configuration
    pub ipv4_addresses: Vec<(String, String, u8)>, // (ip, subnet_mask, prefix_len)
    pub ipv6_addresses: Vec<String>,
    pub default_gateways: Vec<String>,
    pub dns_servers: Vec<String>,
    pub dhcp_enabled: Option<bool>,
    pub dhcp_server: Option<String>,
    pub mac_address: Option<String>,
    pub in_octets: u64,
    pub out_octets: u64,
}

impl Default for ConnectedNetworkInfo {
    fn default() -> Self {
        Self {
            is_connected: false,
            status_label: "Disconnected".to_string(),
            connection_type: ConnectionType::Disconnected,
            adapter_id: None,
            adapter_name: String::new(),
            adapter_description: String::new(),
            ssid: None,
            bssid: None,
            signal_percent: None,
            rssi_dbm: None,
            signal_quality: None,
            frequency_mhz: None,
            band: None,
            channel: None,
            radio_type: None,
            wifi_generation: None,
            channel_width_mhz: None,
            security_type: None,
            auth_method: None,
            encryption_cipher: None,
            rx_link_speed_bps: 0,
            tx_link_speed_bps: 0,
            ipv4_addresses: Vec::new(),
            ipv6_addresses: Vec::new(),
            default_gateways: Vec::new(),
            dns_servers: Vec::new(),
            dhcp_enabled: None,
            dhcp_server: None,
            mac_address: None,
            in_octets: 0,
            out_octets: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AvailableAccessPoint {
    /// `None` when the AP does not broadcast an SSID (displayed as "Hidden Network").
    pub ssid: Option<String>,
    pub bssid: String,
    pub signal_percent: u32,
    /// Only populated when the Windows WLAN driver reports a valid RSSI in `-120..=-1` dBm.
    pub rssi_dbm: Option<i32>,
    pub signal_quality: SignalQualityTier,
    pub frequency_mhz: Option<u32>,
    pub band: WifiBand,
    pub channel: Option<u32>,
    pub channel_width_mhz: Option<u32>,
    pub security_type: String,
    pub auth_method: String,
    pub encryption_cipher: String,
    pub radio_type: String,
    #[allow(dead_code)]
    pub wifi_generation: WifiGeneration,
    pub is_connected: bool,
    pub has_saved_profile: bool,
    pub profile_name: Option<String>,
    pub beacon_interval_ms: Option<u16>,
}

impl AvailableAccessPoint {
    pub fn display_ssid(&self) -> &str {
        match &self.ssid {
            Some(s) if !s.is_empty() => s.as_str(),
            _ => "Hidden Network",
        }
    }

    pub fn is_hidden(&self) -> bool {
        self.ssid.as_ref().map(|s| s.is_empty()).unwrap_or(true)
    }
}

#[derive(Debug, Clone)]
pub struct DetailedAdapterInfo {
    /// LUID 16-char hex ID (matches `NetworkMonitor` for live speed lookup)
    pub id: String,
    pub interface_index: u32,
    pub name: String,
    pub description: String,
    pub manufacturer: Option<String>,
    pub driver_version: Option<String>,
    pub category: AdapterCategory,
    pub is_physical: bool,
    pub interface_type_label: String,
    pub mac_address: Option<String>,
    pub oper_status: String,
    pub connection_state: String,
    pub is_connected: bool,
    pub rx_link_speed_bps: u64,
    pub tx_link_speed_bps: u64,
    pub ipv4_addresses: Vec<(String, String, u8)>,
    pub ipv6_addresses: Vec<String>,
    pub gateways: Vec<String>,
    pub dns_servers: Vec<String>,
    pub dhcp_enabled: Option<bool>,
    pub dhcp_server: Option<String>,
    pub mtu: Option<u32>,
    pub in_octets: u64,
    pub out_octets: u64,
    pub guid_key: String,
}

#[derive(Debug, Clone)]
pub struct NetworkDiagnosticsSnapshot {
    pub connected: ConnectedNetworkInfo,
    pub access_points: Vec<AvailableAccessPoint>,
    pub adapters: Vec<DetailedAdapterInfo>,
    pub wlan_status: WlanHardwareStatus,
    pub scan_warning: Option<String>,
    pub scanned_at: String,
}

/// Convert center frequency in MHz to IEEE 802.11 `(WifiBand, Option<channel>)`.
/// Never infers band from SSID.
pub fn frequency_to_band_and_channel(freq_mhz: u32) -> (WifiBand, Option<u32>) {
    if freq_mhz == 2484 {
        (WifiBand::Band24Ghz, Some(14))
    } else if (2412..=2472).contains(&freq_mhz) && (freq_mhz - 2407) % 5 == 0 {
        (WifiBand::Band24Ghz, Some((freq_mhz - 2407) / 5))
    } else if (2400..=2500).contains(&freq_mhz) {
        (WifiBand::Band24Ghz, None)
    } else if (5160..=5885).contains(&freq_mhz) && (freq_mhz - 5000) % 5 == 0 {
        (WifiBand::Band5Ghz, Some((freq_mhz - 5000) / 5))
    } else if (4900..=5900).contains(&freq_mhz) {
        (WifiBand::Band5Ghz, None)
    } else if freq_mhz == 5935 {
        (WifiBand::Band6Ghz, Some(2))
    } else if (5955..=7115).contains(&freq_mhz) && (freq_mhz - 5950) % 5 == 0 {
        (WifiBand::Band6Ghz, Some((freq_mhz - 5950) / 5))
    } else if (5925..=7125).contains(&freq_mhz) {
        (WifiBand::Band6Ghz, None)
    } else {
        (WifiBand::Unknown, None)
    }
}

/// Safely parse IEEE 802.11 Information Elements (IEs) from a BSS entry to extract
/// actual reported channel width (20 / 40 / 80 / 160 / 320 MHz) when present.
pub fn parse_channel_width_from_ies(ies: &[u8]) -> Option<u32> {
    let mut pos = 0usize;
    let mut width_mhz: Option<u32> = None;

    while pos + 2 <= ies.len() {
        let elem_id = ies[pos];
        let elem_len = ies[pos + 1] as usize;
        pos += 2;
        if pos + elem_len > ies.len() {
            break;
        }
        let data = &ies[pos..pos + elem_len];
        pos += elem_len;

        match elem_id {
            // HT Operation IE (802.11n): byte 1 bit 2 = STA Channel Width (0 = 20 MHz, 1 = 40 MHz)
            61 if data.len() >= 2 => {
                let ht_w = if (data[1] & 0x04) != 0 { 40 } else { 20 };
                width_mhz = Some(width_mhz.map_or(ht_w, |cur| cur.max(ht_w)));
            }
            // VHT Operation IE (802.11ac): byte 0 = Channel Width (0=20/40, 1=80/160, 2=160, 3=80+80)
            192 if data.len() >= 3 => {
                let vht_w = match data[0] {
                    1 => {
                        let ccfs0 = data[1] as i32;
                        let ccfs1 = data[2] as i32;
                        if ccfs1 > 0 && (ccfs1 - ccfs0).abs() == 8 {
                            Some(160)
                        } else {
                            Some(80)
                        }
                    }
                    2 | 3 => Some(160),
                    _ => None,
                };
                if let Some(w) = vht_w {
                    width_mhz = Some(width_mhz.map_or(w, |cur| cur.max(w)));
                }
            }
            // Extension Element ID 255
            255 if !data.is_empty() => {
                let ext_id = data[0];
                // HE Operation IE (802.11ax, Ext ID 36): 6 GHz Operation Info if bit 17 set
                if ext_id == 36 && data.len() >= 10 {
                    let params = u32::from_le_bytes([data[1], data[2], data[3], 0]);
                    let vht_info_present = (params & (1 << 14)) != 0;
                    let co_hosted_present = (params & (1 << 15)) != 0;
                    let six_ghz_present = (params & (1 << 17)) != 0;
                    if six_ghz_present {
                        let mut off = 7usize; // 1 ext + 3 params + 1 bss color + 2 basic mcs
                        if vht_info_present {
                            off += 3;
                        }
                        if co_hosted_present {
                            off += 1;
                        }
                        if off + 2 <= data.len() {
                            let ctrl = data[off + 1];
                            let w = match ctrl & 0x03 {
                                0 => 20,
                                1 => 40,
                                2 => 80,
                                3 => 160,
                                _ => 20,
                            };
                            width_mhz = Some(width_mhz.map_or(w, |cur| cur.max(w)));
                        }
                    }
                }
                // EHT Operation IE (802.11be, Ext ID 106)
                if ext_id == 106 && data.len() >= 7 {
                    let op_info_present = (data[1] & 0x01) != 0;
                    if op_info_present {
                        let ctrl = data[6];
                        let w = match ctrl & 0x07 {
                            0 => 20,
                            1 => 40,
                            2 => 80,
                            3 => 160,
                            4 => 320,
                            _ => 20,
                        };
                        width_mhz = Some(width_mhz.map_or(w, |cur| cur.max(w)));
                    }
                }
            }
            _ => {}
        }
    }

    width_mhz
}

pub fn format_auth_and_security(
    auth: DOT11_AUTH_ALGORITHM,
    security_enabled: bool,
) -> (String, String) {
    if !security_enabled && auth == DOT11_AUTH_ALGO_80211_OPEN {
        return ("Open".to_string(), "Open (Unsecured)".to_string());
    }
    match auth {
        a if a == DOT11_AUTH_ALGO_WPA3_SAE => {
            ("WPA3-Personal".to_string(), "WPA3-SAE".to_string())
        }
        a if a == DOT11_AUTH_ALGO_WPA3_ENT_192 => (
            "WPA3-Enterprise 192-bit".to_string(),
            "WPA3-Enterprise (192-bit)".to_string(),
        ),
        a if a == DOT11_AUTH_ALGO_WPA3_ENT || a == DOT11_AUTH_ALGO_WPA3 => (
            "WPA3-Enterprise".to_string(),
            "WPA3-Enterprise (802.1X)".to_string(),
        ),
        a if a == DOT11_AUTH_ALGO_RSNA_PSK => {
            ("WPA2-Personal".to_string(), "WPA2-PSK (RSNA)".to_string())
        }
        a if a == DOT11_AUTH_ALGO_RSNA => (
            "WPA2-Enterprise".to_string(),
            "WPA2-Enterprise (802.1X)".to_string(),
        ),
        a if a == DOT11_AUTH_ALGO_WPA_PSK => {
            ("WPA-Personal".to_string(), "WPA-PSK".to_string())
        }
        a if a == DOT11_AUTH_ALGO_WPA => {
            ("WPA-Enterprise".to_string(), "WPA-Enterprise".to_string())
        }
        a if a == DOT11_AUTH_ALGO_WPA_NONE => {
            ("WPA-None".to_string(), "WPA-None".to_string())
        }
        a if a == DOT11_AUTH_ALGO_80211_SHARED_KEY => {
            ("WEP".to_string(), "802.11 Shared Key (WEP)".to_string())
        }
        a if a == DOT11_AUTH_ALGO_80211_OPEN => {
            if security_enabled {
                ("WEP / Enhanced Open".to_string(), "802.11 Open (Encrypted)".to_string())
            } else {
                ("Open".to_string(), "Open (Unsecured)".to_string())
            }
        }
        _ => ("Not Available".to_string(), "Not Available".to_string()),
    }
}

pub fn format_cipher(cipher: DOT11_CIPHER_ALGORITHM) -> String {
    match cipher {
        c if c == DOT11_CIPHER_ALGO_NONE => "None".to_string(),
        c if c == DOT11_CIPHER_ALGO_CCMP => "AES-CCMP".to_string(),
        c if c == DOT11_CIPHER_ALGO_GCMP => "AES-GCMP-128".to_string(),
        c if c == DOT11_CIPHER_ALGO_GCMP_256 => "AES-GCMP-256".to_string(),
        c if c == DOT11_CIPHER_ALGO_TKIP => "TKIP".to_string(),
        c if c == DOT11_CIPHER_ALGO_WEP40 => "WEP-40".to_string(),
        c if c == DOT11_CIPHER_ALGO_WEP104 => "WEP-104".to_string(),
        c if c == DOT11_CIPHER_ALGO_WEP => "WEP".to_string(),
        c if c == DOT11_CIPHER_ALGO_BIP => "BIP-CMAC-128".to_string(),
        _ => "Not Available".to_string(),
    }
}

pub fn format_phy_type(phy: DOT11_PHY_TYPE, band: WifiBand) -> (String, WifiGeneration) {
    match phy {
        p if p == dot11_phy_type_eht => ("802.11be (Wi-Fi 7)".to_string(), WifiGeneration::Wifi7),
        p if p == dot11_phy_type_he => {
            if band == WifiBand::Band6Ghz {
                ("802.11ax (Wi-Fi 6E)".to_string(), WifiGeneration::Wifi6E)
            } else {
                ("802.11ax (Wi-Fi 6)".to_string(), WifiGeneration::Wifi6)
            }
        }
        p if p == dot11_phy_type_vht => ("802.11ac (Wi-Fi 5)".to_string(), WifiGeneration::Wifi5),
        p if p == dot11_phy_type_ht => ("802.11n (Wi-Fi 4)".to_string(), WifiGeneration::Wifi4),
        p if p == dot11_phy_type_erp => ("802.11g".to_string(), WifiGeneration::Legacy),
        p if p == dot11_phy_type_ofdm => ("802.11a".to_string(), WifiGeneration::Legacy),
        p if p == dot11_phy_type_hrdsss => ("802.11b".to_string(), WifiGeneration::Legacy),
        p if p == dot11_phy_type_dsss => ("802.11 DSSS".to_string(), WifiGeneration::Legacy),
        p if p == dot11_phy_type_fhss => ("802.11 FHSS".to_string(), WifiGeneration::Legacy),
        p if p == dot11_phy_type_irbaseband => ("802.11 IR".to_string(), WifiGeneration::Legacy),
        _ => ("Not Available".to_string(), WifiGeneration::Legacy),
    }
}

fn utf16_array_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn prefix_len_to_ipv4_mask(prefix_len: u8) -> String {
    let mask: u32 = if prefix_len == 0 {
        0
    } else if prefix_len >= 32 {
        u32::MAX
    } else {
        !0u32 << (32 - prefix_len)
    };
    Ipv4Addr::from(mask).to_string()
}

unsafe fn sockaddr_to_string(sa: *const SOCKADDR) -> Option<(bool, String)> {
    if sa.is_null() {
        return None;
    }
    let family = (*sa).sa_family;
    if family == AF_INET {
        let sin = &*(sa as *const SOCKADDR_IN);
        let o = sin.sin_addr.S_un.S_un_b;
        Some((true, Ipv4Addr::new(o.s_b1, o.s_b2, o.s_b3, o.s_b4).to_string()))
    } else if family == AF_INET6 {
        let sin6 = &*(sa as *const SOCKADDR_IN6);
        Some((false, Ipv6Addr::from(sin6.sin6_addr.u.Byte).to_string()))
    } else {
        None
    }
}

/// Read driver manufacturer (`ProviderName`) and `DriverVersion` for all network adapters
/// from Windows Registry `HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}`,
/// keyed by normalized lowercase `NetCfgInstanceId` GUID.
fn query_registry_driver_metadata() -> HashMap<String, (Option<String>, Option<String>)> {
    let mut map = HashMap::new();
    let class_key_path = to_wide(
        "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e972-e325-11ce-bfc1-08002be10318}",
    );

    let read_reg_sz = |hkey: HKEY, name: &str| -> Option<String> {
        let wname = to_wide(name);
        let mut buf = [0u8; 512];
        let mut len = buf.len() as u32;
        let mut vtype = REG_VALUE_TYPE::default();
        unsafe {
            if RegQueryValueExW(
                hkey,
                PCWSTR(wname.as_ptr()),
                None,
                Some(&mut vtype),
                Some(buf.as_mut_ptr()),
                Some(&mut len),
            )
            .is_ok()
                && vtype == REG_SZ
                && len >= 2
            {
                let slice =
                    std::slice::from_raw_parts(buf.as_ptr() as *const u16, (len as usize) / 2);
                let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                let s = String::from_utf16_lossy(&slice[..end]).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    };

    unsafe {
        let mut root_key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(class_key_path.as_ptr()),
            0,
            KEY_READ,
            &mut root_key,
        )
        .is_err()
        {
            return map;
        }

        let mut idx = 0u32;
        loop {
            let mut sub_buf = [0u16; 128];
            let mut sub_len = sub_buf.len() as u32;
            let status = RegEnumKeyExW(
                root_key,
                idx,
                windows::core::PWSTR(sub_buf.as_mut_ptr()),
                &mut sub_len,
                None,
                windows::core::PWSTR::null(),
                None,
                None,
            );
            if status.is_err() {
                break;
            }
            idx += 1;

            let mut sub_key = HKEY::default();
            if RegOpenKeyExW(
                root_key,
                PCWSTR(sub_buf.as_ptr()),
                0,
                KEY_READ,
                &mut sub_key,
            )
            .is_ok()
            {
                if let Some(cfg_id) = read_reg_sz(sub_key, "NetCfgInstanceId") {
                    let norm = cfg_id
                        .trim_matches(|c| c == '{' || c == '}')
                        .to_ascii_lowercase();
                    let provider = read_reg_sz(sub_key, "ProviderName");
                    let driver_ver = read_reg_sz(sub_key, "DriverVersion");
                    map.insert(norm, (provider, driver_ver));
                }
                let _ = RegCloseKey(sub_key);
            }
        }

        let _ = RegCloseKey(root_key);
    }

    map
}

/// Query default gateways from Windows IP Forward Table (`GetIpForwardTable2`) keyed by LUID,
/// supplementing `GetAdaptersAddresses` when route gateways are present.
fn query_route_gateways_by_luid() -> HashMap<u64, Vec<String>> {
    let mut map: HashMap<u64, Vec<String>> = HashMap::new();
    let mut table_ptr: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();

    unsafe {
        if GetIpForwardTable2(AF_UNSPEC, &mut table_ptr).is_err() || table_ptr.is_null() {
            return map;
        }
        let count = (*table_ptr).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);

        for row in rows {
            // Default route has PrefixLength == 0
            if row.DestinationPrefix.PrefixLength != 0 {
                continue;
            }
            let family = row.NextHop.si_family;
            let ip_opt = if family == AF_INET {
                let o = row.NextHop.Ipv4.sin_addr.S_un.S_un_b;
                let ip = Ipv4Addr::new(o.s_b1, o.s_b2, o.s_b3, o.s_b4);
                if !ip.is_unspecified() {
                    Some(ip.to_string())
                } else {
                    None
                }
            } else if family == AF_INET6 {
                let ip = Ipv6Addr::from(row.NextHop.Ipv6.sin6_addr.u.Byte);
                if !ip.is_unspecified() {
                    Some(ip.to_string())
                } else {
                    None
                }
            } else {
                None
            };

            if let Some(ip) = ip_opt {
                let entry = map.entry(row.InterfaceLuid.Value).or_default();
                if !entry.contains(&ip) {
                    entry.push(ip);
                }
            }
        }

        FreeMibTable(table_ptr as *const _);
    }

    map
}

struct RawIpAdapterInfo {
    mac_address: Option<String>,
    ipv4_addresses: Vec<(String, String, u8)>,
    ipv6_addresses: Vec<String>,
    gateways: Vec<String>,
    dns_servers: Vec<String>,
    dhcp_enabled: bool,
    dhcp_server: Option<String>,
    mtu: Option<u32>,
}

fn query_all_ip_adapters() -> HashMap<u64, RawIpAdapterInfo> {
    let mut map = HashMap::new();
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_INCLUDE_PREFIX;
    let mut buf_len: u32 = 48 * 1024;
    let mut buf: Vec<u8> = vec![0u8; buf_len as usize];

    unsafe {
        let mut status = GetAdaptersAddresses(
            AF_UNSPEC.0 as u32,
            flags,
            None,
            Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
            &mut buf_len,
        );
        if status == ERROR_BUFFER_OVERFLOW.0 {
            buf.resize(buf_len as usize, 0);
            status = GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut buf_len,
            );
        }
        if status != ERROR_SUCCESS.0 {
            return map;
        }

        let mut curr = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !curr.is_null() {
            let a = &*curr;
            let luid = a.Luid.Value;

            let phys_len = (a.PhysicalAddressLength as usize).min(a.PhysicalAddress.len());
            let mac_address = if phys_len > 0 {
                let mac = a.PhysicalAddress[..phys_len]
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(":");
                if mac.chars().all(|c| c == '0' || c == ':') {
                    None
                } else {
                    Some(mac)
                }
            } else {
                None
            };

            let mut ipv4_addresses = Vec::new();
            let mut ipv6_addresses = Vec::new();
            let mut ua = a.FirstUnicastAddress;
            while !ua.is_null() {
                let u = &*ua;
                if let Some((is_v4, ip)) = sockaddr_to_string(u.Address.lpSockaddr) {
                    if is_v4 {
                        let mask = prefix_len_to_ipv4_mask(u.OnLinkPrefixLength);
                        ipv4_addresses.push((ip, mask, u.OnLinkPrefixLength));
                    } else {
                        ipv6_addresses.push(ip);
                    }
                }
                ua = u.Next;
            }

            let mut gateways = Vec::new();
            let mut gw = a.FirstGatewayAddress;
            while !gw.is_null() {
                let g = &*gw;
                if let Some((_, ip)) = sockaddr_to_string(g.Address.lpSockaddr) {
                    if !gateways.contains(&ip) {
                        gateways.push(ip);
                    }
                }
                gw = g.Next;
            }

            let mut dns_servers = Vec::new();
            let mut dns = a.FirstDnsServerAddress;
            while !dns.is_null() {
                let d = &*dns;
                if let Some((_, ip)) = sockaddr_to_string(d.Address.lpSockaddr) {
                    if !ip.starts_with("fec0:") && !dns_servers.contains(&ip) {
                        dns_servers.push(ip);
                    }
                }
                dns = d.Next;
            }

            let dhcp_enabled = (a.Anonymous2.Flags & 0x0004) != 0;
            let dhcp_server = sockaddr_to_string(a.Dhcpv4Server.lpSockaddr).map(|(_, ip)| ip);
            let mtu = if a.Mtu > 0 && a.Mtu < u32::MAX {
                Some(a.Mtu)
            } else {
                None
            };

            map.insert(
                luid,
                RawIpAdapterInfo {
                    mac_address,
                    ipv4_addresses,
                    ipv6_addresses,
                    gateways,
                    dns_servers,
                    dhcp_enabled,
                    dhcp_server,
                    mtu,
                },
            );

            curr = a.Next;
        }
    }

    map
}

fn classify_adapter(
    if_type: u32,
    is_hardware: bool,
    alias: &str,
    description: &str,
) -> (AdapterCategory, bool) {
    let lower = format!("{} {}", alias, description).to_ascii_lowercase();

    if lower.contains("hyper-v") || lower.contains("vethernet") {
        return (AdapterCategory::HyperV, false);
    }
    if lower.contains("vpn")
        || lower.contains("wireguard")
        || lower.contains("openvpn")
        || lower.contains("tap-windows")
        || lower.contains("wintun")
        || lower.contains("tailscale")
        || lower.contains("zerotier")
        || lower.contains("cisco anyconnect")
        || lower.contains("fortinet")
        || lower.contains("nordlynx")
        || lower.contains("protonvpn")
        || if_type == IF_TYPE_PPP
    {
        return (AdapterCategory::Vpn, false);
    }
    if lower.contains("bluetooth") {
        return (AdapterCategory::Bluetooth, is_hardware);
    }
    if lower.contains("virtual")
        || lower.contains("vmware")
        || lower.contains("virtualbox")
        || lower.contains("wsl")
        || lower.contains("loopback")
        || lower.contains("teredo")
        || lower.contains("isatap")
        || lower.contains("6to4")
        || lower.contains("wan miniport")
        || lower.contains("wi-fi direct")
        || lower.contains("microsoft hosted network")
        || if_type == IF_TYPE_PROP_VIRTUAL
        || if_type == IF_TYPE_TUNNEL
        || if_type == IF_TYPE_SOFTWARE_LOOPBACK
    {
        return (AdapterCategory::Virtual, false);
    }

    match if_type {
        IF_TYPE_IEEE80211 => (AdapterCategory::WiFi, is_hardware),
        IF_TYPE_ETHERNET_CSMACD => (AdapterCategory::Ethernet, is_hardware),
        _ => (AdapterCategory::Other, is_hardware),
    }
}

fn format_if_type(if_type: u32) -> String {
    match if_type {
        IF_TYPE_ETHERNET_CSMACD => "Ethernet (802.3)".to_string(),
        IF_TYPE_IEEE80211 => "IEEE 802.11 Wireless".to_string(),
        IF_TYPE_SOFTWARE_LOOPBACK => "Software Loopback".to_string(),
        IF_TYPE_TUNNEL => "Tunnel".to_string(),
        IF_TYPE_PPP => "PPP / Dial-up".to_string(),
        IF_TYPE_PROP_VIRTUAL => "Virtual Interface".to_string(),
        other => format!("IF Type {other}"),
    }
}

fn is_ndis_filter_layer(desc: &str) -> bool {
    let lower = desc.to_ascii_lowercase();
    lower.contains("qos packet scheduler")
        || lower.contains("wfp ")
        || lower.contains("lightweight filter")
        || lower.contains("npcap")
        || lower.contains("filter-")
        || lower.contains("native wifi filter")
        || lower.contains("mac layer")
}

/// Enumerate all installed Windows network adapters (physical + virtual, Wi-Fi, Ethernet,
/// Bluetooth, VPN, Hyper-V, etc.), excluding only internal NDIS filter layers and loopback.
pub fn query_all_detailed_adapters() -> Vec<DetailedAdapterInfo> {
    let mut adapters = Vec::new();
    let ip_map = query_all_ip_adapters();
    let route_gws = query_route_gateways_by_luid();
    let reg_drivers = query_registry_driver_metadata();

    let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table_ptr).is_err() || table_ptr.is_null() {
            return adapters;
        }
        let count = (*table_ptr).NumEntries as usize;
        let rows: &[MIB_IF_ROW2] =
            std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);

        for row in rows {
            if row.Type == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            let is_hardware = (flags & 0x01) != 0;
            let is_filter = (flags & 0x02) != 0;
            if is_filter {
                continue;
            }

            let alias = utf16_array_to_string(&row.Alias);
            let description = utf16_array_to_string(&row.Description);
            if alias.is_empty() || is_ndis_filter_layer(&description) {
                continue;
            }

            let (category, is_physical) =
                classify_adapter(row.Type, is_hardware, &alias, &description);

            let oper_status = match row.OperStatus {
                s if s == IfOperStatusUp => "Up",
                s if s == IfOperStatusDown => "Down",
                s if s == IfOperStatusDormant => "Dormant",
                s if s == IfOperStatusNotPresent => "Not Present",
                s if s == IfOperStatusTesting => "Testing",
                s if s == IfOperStatusLowerLayerDown => "Lower Layer Down",
                _ => "Unknown",
            }
            .to_string();

            let connection_state = match row.MediaConnectState {
                s if s == MediaConnectStateConnected => "Connected",
                s if s == MediaConnectStateDisconnected => "Disconnected",
                _ => "Unknown",
            }
            .to_string();

            let is_connected = row.OperStatus == IfOperStatusUp
                && row.MediaConnectState == MediaConnectStateConnected;

            let luid_val = row.InterfaceLuid.Value;
            let id = format!("{:016x}", luid_val);
            let guid_key = guid_to_key(&row.InterfaceGuid);

            let (manufacturer, driver_version) = reg_drivers
                .get(&guid_key)
                .cloned()
                .unwrap_or((None, None));

            let mut gateways = Vec::new();
            let (mac_address, ipv4_addresses, ipv6_addresses, dns_servers, dhcp_enabled, dhcp_server, mtu) =
                if let Some(ip) = ip_map.get(&luid_val) {
                    gateways.extend(ip.gateways.iter().cloned());
                    (
                        ip.mac_address.clone(),
                        ip.ipv4_addresses.clone(),
                        ip.ipv6_addresses.clone(),
                        ip.dns_servers.clone(),
                        Some(ip.dhcp_enabled),
                        ip.dhcp_server.clone(),
                        ip.mtu,
                    )
                } else {
                    // Fallback MAC from MIB_IF_ROW2 if GetAdaptersAddresses omitted a disconnected virtual NIC
                    let plen = (row.PhysicalAddressLength as usize).min(row.PhysicalAddress.len());
                    let mac = if plen > 0 {
                        let s = row.PhysicalAddress[..plen]
                            .iter()
                            .map(|b| format!("{b:02X}"))
                            .collect::<Vec<_>>()
                            .join(":");
                        if s.chars().all(|c| c == '0' || c == ':') {
                            None
                        } else {
                            Some(s)
                        }
                    } else {
                        None
                    };
                    let mtu_val = if row.Mtu > 0 && row.Mtu < u32::MAX {
                        Some(row.Mtu)
                    } else {
                        None
                    };
                    (mac, Vec::new(), Vec::new(), Vec::new(), None, None, mtu_val)
                };

            if let Some(rgws) = route_gws.get(&luid_val) {
                for g in rgws {
                    if !gateways.contains(g) {
                        gateways.push(g.clone());
                    }
                }
            }

            adapters.push(DetailedAdapterInfo {
                id,
                interface_index: row.InterfaceIndex,
                name: alias,
                description,
                manufacturer,
                driver_version,
                category,
                is_physical,
                interface_type_label: format_if_type(row.Type),
                mac_address,
                oper_status,
                connection_state,
                is_connected,
                rx_link_speed_bps: row.ReceiveLinkSpeed,
                tx_link_speed_bps: row.TransmitLinkSpeed,
                ipv4_addresses,
                ipv6_addresses,
                gateways,
                dns_servers,
                dhcp_enabled,
                dhcp_server,
                mtu,
                in_octets: row.InOctets,
                out_octets: row.OutOctets,
                guid_key,
            });
        }

        FreeMibTable(table_ptr as *const _);
    }

    // Sort: connected physical first, then disconnected physical, then connected virtual, then other virtual
    adapters.sort_by(|a, b| {
        b.is_connected
            .cmp(&a.is_connected)
            .then_with(|| b.is_physical.cmp(&a.is_physical))
            .then_with(|| a.name.cmp(&b.name))
    });

    adapters
}

struct ScanSync {
    done: Mutex<bool>,
    cvar: Condvar,
}

unsafe extern "system" fn wlan_scan_callback(
    data: *mut L2_NOTIFICATION_DATA,
    context: *mut core::ffi::c_void,
) {
    if data.is_null() || context.is_null() {
        return;
    }
    let notif = &*data;
    if notif.NotificationSource == WLAN_NOTIFICATION_SOURCE_ACM
        && (notif.NotificationCode == wlan_notification_acm_scan_complete.0 as u32
            || notif.NotificationCode == wlan_notification_acm_scan_fail.0 as u32)
    {
        let sync = &*(context as *const ScanSync);
        if let Ok(mut guard) = sync.done.lock() {
            *guard = true;
            sync.cvar.notify_all();
        }
    }
}

struct ActiveWlanConnection {
    guid_key: String,
    ssid: Option<String>,
    bssid: String,
    signal_percent: u32,
    rssi_dbm: Option<i32>,
    frequency_mhz: Option<u32>,
    band: WifiBand,
    channel: Option<u32>,
    radio_type: String,
    wifi_generation: WifiGeneration,
    channel_width_mhz: Option<u32>,
    security_type: String,
    auth_method: String,
    encryption_cipher: String,
    rx_rate_bps: u64,
    tx_rate_bps: u64,
}

struct AvailableNetMeta {
    security_type: String,
    auth_method: String,
    encryption_cipher: String,
    has_saved_profile: bool,
    profile_name: Option<String>,
    is_connected_ssid: bool,
}

/// Perform a full native Windows network diagnostics pass on a background worker thread.
/// If `active_scan` is `true`, triggers `WlanScan` with `WlanRegisterNotification` and waits
/// briefly for fresh results; otherwise reads the current Windows WLAN BSS & available lists.
pub fn collect_network_diagnostics(active_scan: bool) -> NetworkDiagnosticsSnapshot {
    let adapters = query_all_detailed_adapters();
    let mut access_points: Vec<AvailableAccessPoint> = Vec::new();
    let mut active_wlan: Option<ActiveWlanConnection> = None;
    let mut scan_warning: Option<String> = None;
    let mut wlan_status = WlanHardwareStatus::Ready;

    unsafe {
        let mut negotiated_version: u32 = 0;
        let mut raw_handle = HANDLE::default();
        let open_res = WlanOpenHandle(2, None, &mut negotiated_version, &mut raw_handle);
        if open_res != 0 {
            wlan_status = if open_res == 5 {
                WlanHardwareStatus::PermissionDenied(
                    "Access denied opening Windows WLAN service.".to_string(),
                )
            } else {
                WlanHardwareStatus::ServiceUnavailable(format!(
                    "Windows WLAN AutoConfig service unavailable (error {open_res})."
                ))
            };
        } else {
            let handle = WlanHandleGuard(raw_handle);
            let mut iface_list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            let enum_res = WlanEnumInterfaces(handle.0, None, &mut iface_list_ptr);

            if enum_res != 0 || iface_list_ptr.is_null() {
                wlan_status = WlanHardwareStatus::NoWirelessAdapter;
            } else {
                let count = (*iface_list_ptr).dwNumberOfItems as usize;
                if count == 0 {
                    wlan_status = WlanHardwareStatus::NoWirelessAdapter;
                } else {
                    let ifaces = std::slice::from_raw_parts(
                        (*iface_list_ptr).InterfaceInfo.as_ptr(),
                        count,
                    );

                    let mut any_radio_on = false;
                    let mut seen_bssids: HashSet<String> = HashSet::new();

                    for iface in ifaces {
                        let guid = iface.InterfaceGuid;
                        let gkey = guid_to_key(&guid);

                        // Check hardware/software radio state
                        let mut r_size: u32 = 0;
                        let mut r_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
                        let radio_enabled = if WlanQueryInterface(
                            handle.0,
                            &guid,
                            wlan_intf_opcode_radio_state,
                            None,
                            &mut r_size,
                            &mut r_ptr,
                            None,
                        ) == 0
                            && !r_ptr.is_null()
                        {
                            let rs = &*(r_ptr as *const WLAN_RADIO_STATE);
                            let n = (rs.dwNumberOfPhys as usize).min(rs.PhyRadioState.len());
                            let on = (0..n).any(|i| {
                                rs.PhyRadioState[i].dot11SoftwareRadioState == dot11_radio_state_on
                                    && rs.PhyRadioState[i].dot11HardwareRadioState
                                        == dot11_radio_state_on
                            });
                            let off = n > 0
                                && (0..n).all(|i| {
                                    rs.PhyRadioState[i].dot11SoftwareRadioState
                                        == dot11_radio_state_off
                                        || rs.PhyRadioState[i].dot11HardwareRadioState
                                            == dot11_radio_state_off
                                });
                            WlanFreeMemory(r_ptr);
                            on || !off
                        } else {
                            true
                        };

                        if radio_enabled {
                            any_radio_on = true;
                        } else {
                            continue;
                        }

                        // Optional active scan with WlanRegisterNotification + WlanScan
                        if active_scan {
                            let sync = Box::new(ScanSync {
                                done: Mutex::new(false),
                                cvar: Condvar::new(),
                            });
                            let ctx_ptr = &*sync as *const ScanSync as *const core::ffi::c_void;
                            let reg_ok = WlanRegisterNotification(
                                handle.0,
                                WLAN_NOTIFICATION_SOURCE_ACM,
                                BOOL(1),
                                Some(wlan_scan_callback),
                                Some(ctx_ptr),
                                None,
                                None,
                            ) == 0;

                            let scan_res = WlanScan(handle.0, &guid, None, None, None);
                            if scan_res == 0 && reg_ok {
                                if let Ok(guard) = sync.done.lock() {
                                    let _ = sync.cvar.wait_timeout_while(
                                        guard,
                                        Duration::from_secs(4),
                                        |done| !*done,
                                    );
                                }
                            } else if scan_res == 5 {
                                scan_warning = Some(
                                    "Active Wi-Fi scan requires Location permission or elevated privileges; showing cached results."
                                        .to_string(),
                                );
                            } else if scan_res != 0 {
                                scan_warning = Some(format!(
                                    "Active Wi-Fi scan returned code {scan_res}; showing cached results."
                                ));
                            }

                            if reg_ok {
                                let _ = WlanRegisterNotification(
                                    handle.0,
                                    WLAN_NOTIFICATION_SOURCE_NONE,
                                    BOOL(0),
                                    None,
                                    None,
                                    None,
                                    None,
                                );
                            }
                        }

                        // 1. Query current connection attributes if connected
                        let mut active_bssid_for_iface: Option<String> = None;
                        if iface.isState == wlan_interface_state_connected {
                            let mut c_size: u32 = 0;
                            let mut c_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
                            if WlanQueryInterface(
                                handle.0,
                                &guid,
                                wlan_intf_opcode_current_connection,
                                None,
                                &mut c_size,
                                &mut c_ptr,
                                None,
                            ) == 0
                                && !c_ptr.is_null()
                            {
                                let conn = &*(c_ptr as *const WLAN_CONNECTION_ATTRIBUTES);
                                let assoc = &conn.wlanAssociationAttributes;
                                let sec = &conn.wlanSecurityAttributes;

                                let ssid_len = (assoc.dot11Ssid.uSSIDLength as usize)
                                    .min(assoc.dot11Ssid.ucSSID.len());
                                let ssid_str =
                                    String::from_utf8_lossy(&assoc.dot11Ssid.ucSSID[..ssid_len])
                                        .trim_matches('\0')
                                        .to_string();
                                let b = assoc.dot11Bssid;
                                let bssid_str = format!(
                                    "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                                    b[0], b[1], b[2], b[3], b[4], b[5]
                                );
                                active_bssid_for_iface = Some(bssid_str.clone());

                                let (security_type, auth_method) = format_auth_and_security(
                                    sec.dot11AuthAlgorithm,
                                    sec.bSecurityEnabled.as_bool(),
                                );
                                let encryption_cipher = format_cipher(sec.dot11CipherAlgorithm);
                                let phy = assoc.dot11PhyType;
                                let sig = assoc.wlanSignalQuality;
                                let rx_bps = (assoc.ulRxRate as u64) * 1000;
                                let tx_bps = (assoc.ulTxRate as u64) * 1000;

                                WlanFreeMemory(c_ptr);

                                // Query current channel number
                                let mut ch_size: u32 = 0;
                                let mut ch_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
                                let current_ch = if WlanQueryInterface(
                                    handle.0,
                                    &guid,
                                    wlan_intf_opcode_channel_number,
                                    None,
                                    &mut ch_size,
                                    &mut ch_ptr,
                                    None,
                                ) == 0
                                    && !ch_ptr.is_null()
                                    && ch_size >= 4
                                {
                                    let ch = *(ch_ptr as *const u32);
                                    WlanFreeMemory(ch_ptr);
                                    if ch > 0 { Some(ch) } else { None }
                                } else {
                                    None
                                };

                                let (radio_type, wifi_generation) =
                                    format_phy_type(phy, WifiBand::Unknown);

                                active_wlan = Some(ActiveWlanConnection {
                                    guid_key: gkey.clone(),
                                    ssid: if ssid_str.is_empty() {
                                        None
                                    } else {
                                        Some(ssid_str)
                                    },
                                    bssid: bssid_str,
                                    signal_percent: sig,
                                    rssi_dbm: None,
                                    frequency_mhz: None,
                                    band: WifiBand::Unknown,
                                    channel: current_ch,
                                    radio_type,
                                    wifi_generation,
                                    channel_width_mhz: None,
                                    security_type,
                                    auth_method,
                                    encryption_cipher,
                                    rx_rate_bps: rx_bps,
                                    tx_rate_bps: tx_bps,
                                });
                            }
                        }

                        // 2. Query Available Network List (security capabilities + saved profile status)
                        // Note: We only use this to enrich BSS entries that are actually detected on air!
                        let mut avail_meta: HashMap<String, AvailableNetMeta> = HashMap::new();
                        let mut avail_ptr: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
                        if WlanGetAvailableNetworkList(
                            handle.0,
                            &guid,
                            0,
                            None,
                            &mut avail_ptr,
                        ) == 0
                            && !avail_ptr.is_null()
                        {
                            let n = (*avail_ptr).dwNumberOfItems as usize;
                            let nets = std::slice::from_raw_parts(
                                (*avail_ptr).Network.as_ptr(),
                                n,
                            );
                            for net in nets {
                                let slen = (net.dot11Ssid.uSSIDLength as usize)
                                    .min(net.dot11Ssid.ucSSID.len());
                                let ssid_key =
                                    String::from_utf8_lossy(&net.dot11Ssid.ucSSID[..slen])
                                        .trim_matches('\0')
                                        .to_string();
                                let (sec_type, auth_method) = format_auth_and_security(
                                    net.dot11DefaultAuthAlgorithm,
                                    net.bSecurityEnabled.as_bool(),
                                );
                                let cipher = format_cipher(net.dot11DefaultCipherAlgorithm);
                                let has_profile =
                                    (net.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE) != 0;
                                let is_conn =
                                    (net.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED) != 0;
                                let prof_name = utf16_array_to_string(&net.strProfileName);

                                // Prefer the entry that is connected or has a profile when duplicates exist
                                let replace = match avail_meta.get(&ssid_key) {
                                    None => true,
                                    Some(existing) => {
                                        (is_conn && !existing.is_connected_ssid)
                                            || (has_profile && !existing.has_saved_profile)
                                    }
                                };
                                if replace {
                                    avail_meta.insert(
                                        ssid_key,
                                        AvailableNetMeta {
                                            security_type: sec_type,
                                            auth_method,
                                            encryption_cipher: cipher,
                                            has_saved_profile: has_profile,
                                            profile_name: if prof_name.is_empty() {
                                                None
                                            } else {
                                                Some(prof_name)
                                            },
                                            is_connected_ssid: is_conn,
                                        },
                                    );
                                }
                            }
                            WlanFreeMemory(avail_ptr as *mut _);
                        }

                        // 3. Query WLAN BSS List (per-BSSID access point radio telemetry)
                        let mut bss_ptr: *mut WLAN_BSS_LIST = std::ptr::null_mut();
                        let bss_res = WlanGetNetworkBssList(
                            handle.0,
                            &guid,
                            None,
                            dot11_BSS_type_any,
                            false,
                            None,
                            &mut bss_ptr,
                        );
                        if bss_res == 0 && !bss_ptr.is_null() {
                            let n = (*bss_ptr).dwNumberOfItems as usize;
                            let entries = std::slice::from_raw_parts(
                                (*bss_ptr).wlanBssEntries.as_ptr(),
                                n,
                            );

                            for entry in entries {
                                let b = entry.dot11Bssid;
                                let bssid_str = format!(
                                    "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                                    b[0], b[1], b[2], b[3], b[4], b[5]
                                );

                                // Deduplicate only identical BSSIDs across multi-adapter scans
                                if !seen_bssids.insert(bssid_str.clone()) {
                                    continue;
                                }

                                let slen = (entry.dot11Ssid.uSSIDLength as usize)
                                    .min(entry.dot11Ssid.ucSSID.len());
                                let raw_ssid =
                                    String::from_utf8_lossy(&entry.dot11Ssid.ucSSID[..slen])
                                        .trim_matches('\0')
                                        .to_string();
                                let ssid_opt = if raw_ssid.is_empty() {
                                    None
                                } else {
                                    Some(raw_ssid.clone())
                                };

                                let freq_mhz = if entry.ulChCenterFrequency > 0 {
                                    Some(entry.ulChCenterFrequency / 1000)
                                } else {
                                    None
                                };
                                let (band, channel) = freq_mhz
                                    .map(frequency_to_band_and_channel)
                                    .unwrap_or((WifiBand::Unknown, None));

                                let (radio_type, wifi_generation) =
                                    format_phy_type(entry.dot11BssPhyType, band);

                                // Parse actual 802.11 IEs from the BSS entry buffer safely
                                let channel_width_mhz = if entry.ulIeSize > 0
                                    && entry.ulIeOffset as usize >= std::mem::size_of::<WLAN_BSS_ENTRY>()
                                    && entry.ulIeSize <= 16_384
                                {
                                    let entry_base = entry as *const WLAN_BSS_ENTRY as *const u8;
                                    let ie_ptr = entry_base.add(entry.ulIeOffset as usize);
                                    let ie_slice =
                                        std::slice::from_raw_parts(ie_ptr, entry.ulIeSize as usize);
                                    parse_channel_width_from_ies(ie_slice)
                                } else {
                                    None
                                };

                                // Only expose dBm if driver reported a valid negative RSSI
                                let rssi_dbm = if (-120..=-1).contains(&entry.lRssi) {
                                    Some(entry.lRssi)
                                } else {
                                    None
                                };
                                let signal_percent = entry.uLinkQuality.min(100);
                                let is_connected_ap = active_bssid_for_iface
                                    .as_deref()
                                    .map(|ab| ab == bssid_str)
                                    .unwrap_or(false);

                                // Enrich active connection with exact BSS frequency, RSSI, channel width, band
                                if is_connected_ap {
                                    if let Some(ref mut aw) = active_wlan {
                                        aw.rssi_dbm = rssi_dbm;
                                        aw.frequency_mhz = freq_mhz;
                                        aw.band = band;
                                        if channel.is_some() {
                                            aw.channel = channel;
                                        }
                                        aw.channel_width_mhz = channel_width_mhz;
                                        let (rt, wg) =
                                            format_phy_type(entry.dot11BssPhyType, band);
                                        if aw.radio_type == "Not Available" || band == WifiBand::Band6Ghz {
                                            aw.radio_type = rt;
                                            aw.wifi_generation = wg;
                                        }
                                    }
                                }

                                // Match advertised security & saved profile from AvailableNetworkList
                                // (distinct from active connection's negotiated security)
                                let meta = avail_meta.get(&raw_ssid);
                                let (security_type, auth_method, encryption_cipher, has_saved_profile, profile_name) =
                                    if let Some(m) = meta {
                                        (
                                            m.security_type.clone(),
                                            m.auth_method.clone(),
                                            m.encryption_cipher.clone(),
                                            m.has_saved_profile,
                                            m.profile_name.clone(),
                                        )
                                    } else {
                                        // Privacy bit (bit 4) in 802.11 Capability Info distinguishes Open vs Protected
                                        let privacy_bit = (entry.usCapabilityInformation & 0x0010) != 0;
                                        if privacy_bit {
                                            (
                                                "Secured".to_string(),
                                                "Not Available".to_string(),
                                                "Not Available".to_string(),
                                                false,
                                                None,
                                            )
                                        } else {
                                            (
                                                "Open".to_string(),
                                                "Open (Unsecured)".to_string(),
                                                "None".to_string(),
                                                false,
                                                None,
                                            )
                                        }
                                    };

                                access_points.push(AvailableAccessPoint {
                                    ssid: ssid_opt,
                                    bssid: bssid_str,
                                    signal_percent,
                                    rssi_dbm,
                                    signal_quality: SignalQualityTier::from_percent(signal_percent),
                                    frequency_mhz: freq_mhz,
                                    band,
                                    channel,
                                    channel_width_mhz,
                                    security_type,
                                    auth_method,
                                    encryption_cipher,
                                    radio_type,
                                    wifi_generation,
                                    is_connected: is_connected_ap,
                                    has_saved_profile,
                                    profile_name,
                                    beacon_interval_ms: if entry.usBeaconPeriod > 0 {
                                        Some(entry.usBeaconPeriod)
                                    } else {
                                        None
                                    },
                                });
                            }

                            WlanFreeMemory(bss_ptr as *mut _);
                        } else if bss_res == 5 {
                            scan_warning = Some(
                                "Windows Location Services are required to list nearby Wi-Fi access points."
                                    .to_string(),
                            );
                        }
                    }

                    if !any_radio_on {
                        wlan_status = WlanHardwareStatus::AdapterDisabled;
                    }
                }
                WlanFreeMemory(iface_list_ptr as *mut _);
            }
        }
    }

    // Build ConnectedNetworkInfo: prefer active Ethernet with gateway, or active Wi-Fi, or any connected adapter
    let connected = build_connected_network_info(&adapters, active_wlan.as_ref());

    // Default sort access points by signal strength descending (connected first on ties)
    access_points.sort_by(|a, b| {
        b.signal_percent
            .cmp(&a.signal_percent)
            .then_with(|| b.is_connected.cmp(&a.is_connected))
            .then_with(|| a.display_ssid().cmp(b.display_ssid()))
    });

    NetworkDiagnosticsSnapshot {
        connected,
        access_points,
        adapters,
        wlan_status,
        scan_warning,
        scanned_at: Local::now().format("%H:%M:%S").to_string(),
    }
}

fn build_connected_network_info(
    adapters: &[DetailedAdapterInfo],
    active_wlan: Option<&ActiveWlanConnection>,
) -> ConnectedNetworkInfo {
    // Choose primary connected physical adapter (prefer one with a default gateway)
    let primary = adapters
        .iter()
        .find(|a| a.is_connected && a.is_physical && !a.gateways.is_empty())
        .or_else(|| adapters.iter().find(|a| a.is_connected && a.is_physical))
        .or_else(|| adapters.iter().find(|a| a.is_connected && !a.gateways.is_empty()))
        .or_else(|| adapters.iter().find(|a| a.is_connected));

    let Some(adapter) = primary else {
        return ConnectedNetworkInfo::default();
    };

    let connection_type = match adapter.category {
        AdapterCategory::WiFi => ConnectionType::WiFi,
        AdapterCategory::Ethernet => ConnectionType::Ethernet,
        _ => ConnectionType::Other,
    };

    let mut info = ConnectedNetworkInfo {
        is_connected: true,
        status_label: "Connected".to_string(),
        connection_type,
        adapter_id: Some(adapter.id.clone()),
        adapter_name: adapter.name.clone(),
        adapter_description: adapter.description.clone(),
        rx_link_speed_bps: adapter.rx_link_speed_bps,
        tx_link_speed_bps: adapter.tx_link_speed_bps,
        ipv4_addresses: adapter.ipv4_addresses.clone(),
        ipv6_addresses: adapter.ipv6_addresses.clone(),
        default_gateways: adapter.gateways.clone(),
        dns_servers: adapter.dns_servers.clone(),
        dhcp_enabled: adapter.dhcp_enabled,
        dhcp_server: adapter.dhcp_server.clone(),
        mac_address: adapter.mac_address.clone(),
        in_octets: adapter.in_octets,
        out_octets: adapter.out_octets,
        ..Default::default()
    };

    if connection_type == ConnectionType::WiFi {
        if let Some(aw) = active_wlan.filter(|w| w.guid_key == adapter.guid_key).or(active_wlan) {
            info.ssid = aw.ssid.clone();
            info.bssid = Some(aw.bssid.clone());
            info.signal_percent = Some(aw.signal_percent);
            info.rssi_dbm = aw.rssi_dbm;
            info.signal_quality = Some(SignalQualityTier::from_percent(aw.signal_percent));
            info.frequency_mhz = aw.frequency_mhz;
            info.band = Some(aw.band);
            info.channel = aw.channel;
            info.radio_type = Some(aw.radio_type.clone());
            info.wifi_generation = Some(aw.wifi_generation);
            info.channel_width_mhz = aw.channel_width_mhz;
            info.security_type = Some(aw.security_type.clone());
            info.auth_method = Some(aw.auth_method.clone());
            info.encryption_cipher = Some(aw.encryption_cipher.clone());
            if info.rx_link_speed_bps == 0 {
                info.rx_link_speed_bps = aw.rx_rate_bps;
            }
            if info.tx_link_speed_bps == 0 {
                info.tx_link_speed_bps = aw.tx_rate_bps;
            }
        }
    }

    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_frequency_to_band_and_channel() {
        assert_eq!(frequency_to_band_and_channel(2412), (WifiBand::Band24Ghz, Some(1)));
        assert_eq!(frequency_to_band_and_channel(2437), (WifiBand::Band24Ghz, Some(6)));
        assert_eq!(frequency_to_band_and_channel(2484), (WifiBand::Band24Ghz, Some(14)));
        assert_eq!(frequency_to_band_and_channel(5180), (WifiBand::Band5Ghz, Some(36)));
        assert_eq!(frequency_to_band_and_channel(5745), (WifiBand::Band5Ghz, Some(149)));
        assert_eq!(frequency_to_band_and_channel(5955), (WifiBand::Band6Ghz, Some(1)));
        assert_eq!(frequency_to_band_and_channel(6115), (WifiBand::Band6Ghz, Some(33)));
        assert_eq!(frequency_to_band_and_channel(0), (WifiBand::Unknown, None));
    }

    #[test]
    fn test_parse_channel_width_from_ies() {
        // HT Operation IE (ID 61, len 2): STA Channel Width bit (0x04) = 40 MHz
        let ht40 = [61u8, 2, 6, 0x04];
        assert_eq!(parse_channel_width_from_ies(&ht40), Some(40));

        // VHT Operation IE (ID 192, len 3): width=1 (80 MHz), ccfs0=42, ccfs1=0
        let vht80 = [192u8, 3, 1, 42, 0];
        assert_eq!(parse_channel_width_from_ies(&vht80), Some(80));

        // VHT Operation IE: width=1, ccfs0=42, ccfs1=50 (diff 8 => 160 MHz)
        let vht160 = [192u8, 3, 1, 42, 50];
        assert_eq!(parse_channel_width_from_ies(&vht160), Some(160));

        // Malformed / truncated IE must return None safely without panicking
        let truncated = [61u8, 50, 1];
        assert_eq!(parse_channel_width_from_ies(&truncated), None);
    }

    #[test]
    fn test_signal_quality_tiers() {
        assert_eq!(SignalQualityTier::from_percent(95), SignalQualityTier::Excellent);
        assert_eq!(SignalQualityTier::from_percent(80), SignalQualityTier::Excellent);
        assert_eq!(SignalQualityTier::from_percent(65), SignalQualityTier::Good);
        assert_eq!(SignalQualityTier::from_percent(45), SignalQualityTier::Fair);
        assert_eq!(SignalQualityTier::from_percent(20), SignalQualityTier::Weak);
    }

    #[test]
    fn test_adapter_physical_vs_virtual_classification() {
        assert_eq!(
            classify_adapter(IF_TYPE_IEEE80211, true, "Wi-Fi", "Intel(R) Wi-Fi 6E AX211"),
            (AdapterCategory::WiFi, true)
        );
        assert_eq!(
            classify_adapter(IF_TYPE_ETHERNET_CSMACD, false, "vEthernet (WSL)", "Hyper-V Virtual Ethernet Adapter"),
            (AdapterCategory::HyperV, false)
        );
        assert_eq!(
            classify_adapter(IF_TYPE_PROP_VIRTUAL, false, "WireGuard", "WireGuard Tunnel"),
            (AdapterCategory::Vpn, false)
        );
    }

    #[test]
    fn test_hidden_network_label() {
        let ap = AvailableAccessPoint {
            ssid: None,
            bssid: "AA:BB:CC:DD:EE:FF".to_string(),
            signal_percent: 72,
            rssi_dbm: Some(-64),
            signal_quality: SignalQualityTier::Good,
            frequency_mhz: Some(5180),
            band: WifiBand::Band5Ghz,
            channel: Some(36),
            channel_width_mhz: Some(80),
            security_type: "WPA2-Personal".to_string(),
            auth_method: "WPA2-PSK (RSNA)".to_string(),
            encryption_cipher: "AES-CCMP".to_string(),
            radio_type: "802.11ac (Wi-Fi 5)".to_string(),
            wifi_generation: WifiGeneration::Wifi5,
            is_connected: false,
            has_saved_profile: false,
            profile_name: None,
            beacon_interval_ms: Some(100),
        };
        assert!(ap.is_hidden());
        assert_eq!(ap.display_ssid(), "Hidden Network");
    }
}
