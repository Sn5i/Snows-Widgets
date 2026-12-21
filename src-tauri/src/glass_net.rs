//! v1.0 Glass bar: the network icon next to sound (Wi-Fi with its signal, Ethernet, or offline),
//! like the right end of the Windows taskbar.

use serde::Serialize;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct NetStatus {
    /// "wifi", "ethernet" or "none".
    pub kind: String,
    /// Wi-Fi signal, 0 to 100 (0 for the others).
    pub signal: u32,
}

/// The connection Windows is using: an adapter that is up and has a gateway (a way out).
/// Wi-Fi wins over Ethernet only when it's the only one, like the taskbar icon.
pub fn status() -> NetStatus {
    use windows_sys::Win32::NetworkManagement::IpHelper::*;
    let mut size: u32 = 16 * 1024;
    let mut buf: Vec<u64> = Vec::new();
    let mut found_eth = false;
    let mut found_wifi = false;
    unsafe {
        for _ in 0..3 {
            buf.resize((size as usize).div_ceil(8), 0);
            let first = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            let r = GetAdaptersAddresses(0, GAA_FLAG_INCLUDE_GATEWAYS, std::ptr::null(), first, &mut size);
            if r == 111 {
                continue; // ERROR_BUFFER_OVERFLOW: `size` now holds what's needed
            }
            if r != 0 {
                return NetStatus { kind: "none".into(), signal: 0 };
            }
            let mut a = first;
            while !a.is_null() {
                let ad = &*a;
                // IfOperStatusUp, with a gateway; loopback and tunnels have none.
                if ad.OperStatus == 1 && !ad.FirstGatewayAddress.is_null() {
                    match ad.IfType {
                        71 => found_wifi = true, // IF_TYPE_IEEE80211
                        6 => found_eth = true,   // IF_TYPE_ETHERNET_CSMACD
                        _ => {}
                    }
                }
                a = ad.Next;
            }
            break;
        }
    }
    if found_eth {
        NetStatus { kind: "ethernet".into(), signal: 0 }
    } else if found_wifi {
        NetStatus { kind: "wifi".into(), signal: wifi_signal().unwrap_or(100) }
    } else {
        NetStatus { kind: "none".into(), signal: 0 }
    }
}

/// The connected Wi-Fi's signal quality (0 to 100).
fn wifi_signal() -> Option<u32> {
    use windows_sys::Win32::NetworkManagement::WiFi::*;
    unsafe {
        let mut version = 0u32;
        let mut handle = std::ptr::null_mut();
        if WlanOpenHandle(2, std::ptr::null(), &mut version, &mut handle) != 0 {
            return None;
        }
        let mut best = None;
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, std::ptr::null(), &mut list) == 0 && !list.is_null() {
            let n = (*list).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), n);
            for it in items {
                if it.isState != wlan_interface_state_connected {
                    continue;
                }
                let mut size = 0u32;
                let mut data: *mut std::ffi::c_void = std::ptr::null_mut();
                if WlanQueryInterface(
                    handle,
                    &it.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    std::ptr::null(),
                    &mut size,
                    &mut data,
                    std::ptr::null_mut(),
                ) == 0
                    && !data.is_null()
                {
                    let c = &*data.cast::<WLAN_CONNECTION_ATTRIBUTES>();
                    best = Some(best.unwrap_or(0).max(c.wlanAssociationAttributes.wlanSignalQuality));
                    WlanFreeMemory(data);
                }
            }
            WlanFreeMemory(list.cast());
        }
        WlanCloseHandle(handle, std::ptr::null());
        best
    }
}
