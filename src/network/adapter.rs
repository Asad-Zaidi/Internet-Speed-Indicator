use crate::network::wifi::{guid_to_key, query_wifi_details, WifiDetails};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetAdaptersAddresses, GetIfTable2, GAA_FLAG_INCLUDE_GATEWAYS,
    GAA_FLAG_INCLUDE_PREFIX, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
    IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
    MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::{IfOperStatusUp, MediaConnectStateConnected};
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdapterKind {
    Ethernet,
    WiFi,
    Other,
}

impl AdapterKind {
    pub fn label(self) -> &'static str {
        match self {
            AdapterKind::Ethernet => "Ethernet",
            AdapterKind::WiFi => "Wi-Fi",
            AdapterKind::Other => "Network",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NetworkIpDetails {
    pub mac_address: String,
    pub ipv4_addresses: Vec<(String, String)>, // (ip, subnet_mask)
    pub ipv6_addresses: Vec<String>,
    pub gateways: Vec<String>,
    pub dns_servers: Vec<String>,
    pub dhcp_enabled: bool,
    pub dhcp_server: Option<String>,
    pub dns_suffix: String,
    pub mtu: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterInfo {
    /// Stable unique identifier derived from InterfaceLuid.Value
    pub id: String,
    pub alias: String,
    pub description: String,
    pub kind: AdapterKind,
    pub is_connected: bool,
    pub is_hardware: bool,
    pub link_speed_bps: u64,
    pub rx_link_speed_bps: u64,
    pub tx_link_speed_bps: u64,
    pub in_octets: u64,
    pub out_octets: u64,
    pub wifi: Option<WifiDetails>,
    pub ip_details: NetworkIpDetails,
}

fn utf16_array_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

unsafe fn pwstr_to_string(ptr: windows::core::PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    ptr.to_string().unwrap_or_default()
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
        let octets = sin.sin_addr.S_un.S_un_b;
        let ip = Ipv4Addr::new(octets.s_b1, octets.s_b2, octets.s_b3, octets.s_b4);
        Some((true, ip.to_string()))
    } else if family == AF_INET6 {
        let sin6 = &*(sa as *const SOCKADDR_IN6);
        let bytes = sin6.sin6_addr.u.Byte;
        let ip = Ipv6Addr::from(bytes);
        Some((false, ip.to_string()))
    } else {
        None
    }
}

/// Query Windows `GetAdaptersAddresses` to collect IPv4/subnet, IPv6, Gateways, DNS, MAC, DHCP, and MTU
/// keyed by `Luid.Value`.
fn query_ip_details_by_luid() -> HashMap<u64, NetworkIpDetails> {
    let mut map = HashMap::new();
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_INCLUDE_PREFIX;
    let mut buf_len: u32 = 32 * 1024;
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

            // Physical MAC address
            let phys_len = (a.PhysicalAddressLength as usize).min(a.PhysicalAddress.len());
            let mac_address = if phys_len > 0 {
                a.PhysicalAddress[..phys_len]
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(":")
            } else {
                String::new()
            };

            // Unicast IPv4 & IPv6 addresses
            let mut ipv4_addresses = Vec::new();
            let mut ipv6_addresses = Vec::new();
            let mut ua = a.FirstUnicastAddress;
            while !ua.is_null() {
                let u = &*ua;
                if let Some((is_v4, ip)) = sockaddr_to_string(u.Address.lpSockaddr) {
                    if is_v4 {
                        let mask = prefix_len_to_ipv4_mask(u.OnLinkPrefixLength);
                        ipv4_addresses.push((ip, mask));
                    } else {
                        ipv6_addresses.push(ip);
                    }
                }
                ua = u.Next;
            }

            // Default Gateways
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

            // DNS Servers
            let mut dns_servers = Vec::new();
            let mut dns = a.FirstDnsServerAddress;
            while !dns.is_null() {
                let d = &*dns;
                if let Some((_, ip)) = sockaddr_to_string(d.Address.lpSockaddr) {
                    // Skip Windows fec0:: site-local placeholder DNS entries
                    if !ip.starts_with("fec0:") && !dns_servers.contains(&ip) {
                        dns_servers.push(ip);
                    }
                }
                dns = d.Next;
            }

            // DHCPv4 enabled bit (bit 2 of Anonymous2.Flags = IP_ADAPTER_DHCP_ENABLED = 0x0004)
            let dhcp_enabled = (a.Anonymous2.Flags & 0x0004) != 0;
            let dhcp_server = sockaddr_to_string(a.Dhcpv4Server.lpSockaddr).map(|(_, ip)| ip);
            let dns_suffix = pwstr_to_string(a.DnsSuffix);

            map.insert(
                luid,
                NetworkIpDetails {
                    mac_address,
                    ipv4_addresses,
                    ipv6_addresses,
                    gateways,
                    dns_servers,
                    dhcp_enabled,
                    dhcp_server,
                    dns_suffix,
                    mtu: a.Mtu,
                },
            );

            curr = a.Next;
        }
    }

    map
}

fn is_virtual_filter_description(desc: &str) -> bool {
    let lower = desc.to_ascii_lowercase();
    lower.contains("qos packet scheduler")
        || lower.contains("wfp ")
        || lower.contains("lightweight filter")
        || lower.contains("npcap")
        || lower.contains("filter-")
        || lower.contains("miniport-")
        || lower.contains("virtual switch")
        || lower.contains("wan miniport")
        || lower.contains("teredo")
        || lower.contains("6to4")
        || lower.contains("isatap")
        || lower.contains("loopback")
        || lower.contains("kernel debug")
}

/// Query Windows IP Helper API (`GetIfTable2` + `GetAdaptersAddresses`) and WLAN API
/// for physical/active network interfaces with full IP, Gateway, DNS, MAC, and Wi-Fi info.
pub fn query_adapters() -> Vec<AdapterInfo> {
    let mut result = Vec::new();
    let wifi_map = query_wifi_details();
    let ip_map = query_ip_details_by_luid();
    let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();

    unsafe {
        if GetIfTable2(&mut table_ptr).is_err() || table_ptr.is_null() {
            return result;
        }

        let count = (*table_ptr).NumEntries as usize;
        let rows: &[MIB_IF_ROW2] =
            std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);

        for row in rows {
            let if_type = row.Type;
            if if_type == IF_TYPE_SOFTWARE_LOOPBACK || if_type == IF_TYPE_TUNNEL {
                continue;
            }

            // Bit 0 = HardwareInterface, Bit 1 = FilterInterface in InterfaceAndOperStatusFlags._bitfield
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            let is_hardware = (flags & 0x01) != 0;
            let is_filter = (flags & 0x02) != 0;

            if is_filter {
                continue;
            }

            let kind = match if_type {
                IF_TYPE_ETHERNET_CSMACD => AdapterKind::Ethernet,
                IF_TYPE_IEEE80211 => AdapterKind::WiFi,
                _ => AdapterKind::Other,
            };

            // Only include Ethernet, Wi-Fi, or explicit hardware interfaces
            if !is_hardware && kind == AdapterKind::Other {
                continue;
            }

            let alias = utf16_array_to_string(&row.Alias);
            let description = utf16_array_to_string(&row.Description);

            if is_virtual_filter_description(&description) {
                continue;
            }

            let is_connected = row.OperStatus == IfOperStatusUp
                && row.MediaConnectState == MediaConnectStateConnected;

            let luid_val = row.InterfaceLuid.Value;
            let id = format!("{:016x}", luid_val);
            let wifi = if kind == AdapterKind::WiFi {
                wifi_map.get(&guid_to_key(&row.InterfaceGuid)).cloned()
            } else {
                None
            };
            let ip_details = ip_map.get(&luid_val).cloned().unwrap_or_default();

            result.push(AdapterInfo {
                id,
                alias,
                description,
                kind,
                is_connected,
                is_hardware,
                link_speed_bps: row.ReceiveLinkSpeed.max(row.TransmitLinkSpeed),
                rx_link_speed_bps: row.ReceiveLinkSpeed,
                tx_link_speed_bps: row.TransmitLinkSpeed,
                in_octets: row.InOctets,
                out_octets: row.OutOctets,
                wifi,
                ip_details,
            });
        }

        FreeMibTable(table_ptr as *const _);
    }

    // Sort connected hardware adapters first, then alphabetically by alias
    result.sort_by(|a, b| {
        b.is_connected
            .cmp(&a.is_connected)
            .then_with(|| b.is_hardware.cmp(&a.is_hardware))
            .then_with(|| a.alias.cmp(&b.alias))
    });

    result
}
