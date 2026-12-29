use crate::system::to_wide;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::NetworkManagement::WiFi::{
    WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanGetNetworkBssList, WlanGetProfile,
    WlanOpenHandle, WlanQueryInterface, dot11_BSS_type_infrastructure, dot11_phy_type_eht,
    dot11_phy_type_erp, dot11_phy_type_he, dot11_phy_type_hrdsss, dot11_phy_type_ht,
    dot11_phy_type_ofdm, dot11_phy_type_vht, wlan_interface_state_connected,
    wlan_intf_opcode_channel_number, wlan_intf_opcode_current_connection, WLAN_BSS_LIST,
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WLAN_PROFILE_GET_PLAINTEXT_KEY,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WifiGeneration {
    Wifi7,
    Wifi6E,
    Wifi6,
    Wifi5,
    Wifi4,
    Legacy,
}

impl WifiGeneration {
    pub fn short_label(self) -> &'static str {
        match self {
            WifiGeneration::Wifi7 => "Wi-Fi 7",
            WifiGeneration::Wifi6E => "Wi-Fi 6E",
            WifiGeneration::Wifi6 => "Wi-Fi 6",
            WifiGeneration::Wifi5 => "Wi-Fi 5",
            WifiGeneration::Wifi4 => "Wi-Fi 4",
            WifiGeneration::Legacy => "Wi-Fi",
        }
    }

    pub fn standard_label(self) -> &'static str {
        match self {
            WifiGeneration::Wifi7 => "802.11be",
            WifiGeneration::Wifi6E => "802.11ax (6 GHz)",
            WifiGeneration::Wifi6 => "802.11ax",
            WifiGeneration::Wifi5 => "802.11ac",
            WifiGeneration::Wifi4 => "802.11n",
            WifiGeneration::Legacy => "802.11a/b/g",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiDetails {
    pub ssid: String,
    pub bssid: String,
    pub generation: WifiGeneration,
    pub frequency_mhz: Option<u32>,
    pub band: String,
    pub channel: Option<u32>,
    pub signal_quality: u32,
    pub rx_rate_mbps: u32,
    pub tx_rate_mbps: u32,
}

pub fn guid_to_key(g: &GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7],
    )
}

fn infer_freq_and_band(freq_mhz: Option<u32>, channel: Option<u32>) -> (Option<u32>, String) {
    if let Some(f) = freq_mhz {
        let band = if f >= 5925 {
            "6 GHz"
        } else if f >= 4900 {
            "5 GHz"
        } else if f >= 2400 {
            "2.4 GHz"
        } else {
            "Unknown"
        };
        return (Some(f), band.to_string());
    }

    if let Some(ch) = channel {
        if (1..=13).contains(&ch) {
            return (Some(2407 + ch * 5), "2.4 GHz".to_string());
        } else if ch == 14 {
            return (Some(2484), "2.4 GHz".to_string());
        } else if (32..=177).contains(&ch) {
            return (Some(5000 + ch * 5), "5 GHz".to_string());
        }
    }

    (None, "Unknown".to_string())
}

/// Query Windows Native Wi-Fi API (`wlanapi.dll`) for all connected Wi-Fi interfaces,
/// returning a map keyed by normalized interface `GUID`.
pub fn query_wifi_details() -> HashMap<String, WifiDetails> {
    let mut map = HashMap::new();

    unsafe {
        let mut negotiated_version: u32 = 0;
        let mut client_handle = windows::Win32::Foundation::HANDLE::default();
        if WlanOpenHandle(2, None, &mut negotiated_version, &mut client_handle) != 0 {
            return map;
        }

        let mut iface_list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(client_handle, None, &mut iface_list_ptr) != 0
            || iface_list_ptr.is_null()
        {
            let _ = WlanCloseHandle(client_handle, None);
            return map;
        }

        let count = (*iface_list_ptr).dwNumberOfItems as usize;
        let ifaces =
            std::slice::from_raw_parts((*iface_list_ptr).InterfaceInfo.as_ptr(), count);

        for iface in ifaces {
            if iface.isState != wlan_interface_state_connected {
                continue;
            }

            let guid = iface.InterfaceGuid;

            // 1. Current connection attributes (SSID, PHY type, BSSID, signal quality, link rates)
            let mut data_size: u32 = 0;
            let mut data_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            let mut value_type = Default::default();
            if WlanQueryInterface(
                client_handle,
                &guid,
                wlan_intf_opcode_current_connection,
                None,
                &mut data_size,
                &mut data_ptr,
                Some(&mut value_type),
            ) != 0
                || data_ptr.is_null()
            {
                continue;
            }

            let conn = &*(data_ptr as *const WLAN_CONNECTION_ATTRIBUTES);
            let assoc = &conn.wlanAssociationAttributes;

            let ssid_len = (assoc.dot11Ssid.uSSIDLength as usize).min(assoc.dot11Ssid.ucSSID.len());
            let ssid = String::from_utf8_lossy(&assoc.dot11Ssid.ucSSID[..ssid_len]).to_string();
            let phy_type = assoc.dot11PhyType;
            let bssid = assoc.dot11Bssid;
            let signal_quality = assoc.wlanSignalQuality;
            let rx_rate_mbps = assoc.ulRxRate / 1000;
            let tx_rate_mbps = assoc.ulTxRate / 1000;
            let dot11_ssid = assoc.dot11Ssid;

            WlanFreeMemory(data_ptr);

            // 2. Current channel number
            let mut ch_size: u32 = 0;
            let mut ch_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            let channel = if WlanQueryInterface(
                client_handle,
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

            // 3. Center frequency (in kHz) from BSS list matching the connected BSSID
            let mut freq_mhz: Option<u32> = None;
            let mut bss_list_ptr: *mut WLAN_BSS_LIST = std::ptr::null_mut();
            if WlanGetNetworkBssList(
                client_handle,
                &guid,
                Some(&dot11_ssid),
                dot11_BSS_type_infrastructure,
                false,
                None,
                &mut bss_list_ptr,
            ) == 0
                && !bss_list_ptr.is_null()
            {
                let bss_count = (*bss_list_ptr).dwNumberOfItems as usize;
                let entries = std::slice::from_raw_parts(
                    (*bss_list_ptr).wlanBssEntries.as_ptr(),
                    bss_count,
                );
                for entry in entries {
                    if entry.dot11Bssid == bssid && entry.ulChCenterFrequency > 0 {
                        freq_mhz = Some(entry.ulChCenterFrequency / 1000);
                        break;
                    }
                }
                // Fallback to first matching SSID entry if BSSID didn't match exactly
                if freq_mhz.is_none() {
                    if let Some(first) = entries.iter().find(|e| e.ulChCenterFrequency > 0) {
                        freq_mhz = Some(first.ulChCenterFrequency / 1000);
                    }
                }
                WlanFreeMemory(bss_list_ptr as *mut _);
            }

            let (frequency_mhz, band) = infer_freq_and_band(freq_mhz, channel);

            // Derive Wi-Fi generation (distinguishing Wi-Fi 6 vs Wi-Fi 6E by 6 GHz band)
            let generation = if phy_type == dot11_phy_type_eht {
                WifiGeneration::Wifi7
            } else if phy_type == dot11_phy_type_he {
                if frequency_mhz.map(|f| f >= 5925).unwrap_or(false) {
                    WifiGeneration::Wifi6E
                } else {
                    WifiGeneration::Wifi6
                }
            } else if phy_type == dot11_phy_type_vht {
                WifiGeneration::Wifi5
            } else if phy_type == dot11_phy_type_ht {
                WifiGeneration::Wifi4
            } else if phy_type == dot11_phy_type_ofdm
                || phy_type == dot11_phy_type_erp
                || phy_type == dot11_phy_type_hrdsss
            {
                WifiGeneration::Legacy
            } else {
                WifiGeneration::Legacy
            };

            let bssid_str = format!(
                "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                bssid[0], bssid[1], bssid[2], bssid[3], bssid[4], bssid[5]
            );

            map.insert(
                guid_to_key(&guid),
                WifiDetails {
                    ssid,
                    bssid: bssid_str,
                    generation,
                    frequency_mhz,
                    band,
                    channel,
                    signal_quality,
                    rx_rate_mbps,
                    tx_rate_mbps,
                },
            );
        }

        WlanFreeMemory(iface_list_ptr as *mut _);
        let _ = WlanCloseHandle(client_handle, None);
    }

    map
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// On-demand retrieval of the saved Wi-Fi security key for `profile_name` (typically the SSID)
/// using Windows Native Wi-Fi API (`WlanGetProfile` with `WLAN_PROFILE_GET_PLAINTEXT_KEY`).
pub fn query_wifi_password(profile_name: &str) -> Result<String, String> {
    if profile_name.trim().is_empty() {
        return Err("No SSID available".to_string());
    }

    unsafe {
        let mut negotiated_version: u32 = 0;
        let mut client_handle = windows::Win32::Foundation::HANDLE::default();
        if WlanOpenHandle(2, None, &mut negotiated_version, &mut client_handle) != 0 {
            return Err("Unable to open WLAN service".to_string());
        }

        let mut iface_list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(client_handle, None, &mut iface_list_ptr) != 0
            || iface_list_ptr.is_null()
        {
            let _ = WlanCloseHandle(client_handle, None);
            return Err("No Wi-Fi interfaces found".to_string());
        }

        let count = (*iface_list_ptr).dwNumberOfItems as usize;
        let ifaces =
            std::slice::from_raw_parts((*iface_list_ptr).InterfaceInfo.as_ptr(), count);

        let profile_w = to_wide(profile_name);
        let mut last_err = "Password not stored or open network".to_string();

        for iface in ifaces {
            let mut flags = WLAN_PROFILE_GET_PLAINTEXT_KEY;
            let mut xml_ptr = PWSTR::null();
            let res = WlanGetProfile(
                client_handle,
                &iface.InterfaceGuid,
                PCWSTR(profile_w.as_ptr()),
                None,
                &mut xml_ptr,
                Some(&mut flags),
                None,
            );
            if res == 0 && !xml_ptr.is_null() {
                let xml = xml_ptr.to_string().unwrap_or_default();
                WlanFreeMemory(xml_ptr.0 as *mut _);

                if let (Some(start), Some(end)) =
                    (xml.find("<keyMaterial>"), xml.find("</keyMaterial>"))
                {
                    let key_start = start + "<keyMaterial>".len();
                    if key_start <= end {
                        let key = unescape_xml(&xml[key_start..end]);
                        WlanFreeMemory(iface_list_ptr as *mut _);
                        let _ = WlanCloseHandle(client_handle, None);
                        return Ok(key);
                    }
                }
                last_err = "Open network (no password)".to_string();
            } else if res == 5 {
                last_err = "Access denied (run as administrator)".to_string();
            }
        }

        WlanFreeMemory(iface_list_ptr as *mut _);
        let _ = WlanCloseHandle(client_handle, None);
        Err(last_err)
    }
}
