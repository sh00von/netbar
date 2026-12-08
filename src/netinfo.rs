use std::net::Ipv4Addr;
use std::str::FromStr;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::NetworkManagement::IpHelper::{
    IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY, IP_SUCCESS,
};
use windows::Win32::NetworkManagement::WiFi::{
    wlan_interface_state_connected, wlan_intf_opcode_current_connection, WlanCloseHandle,
    WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanQueryInterface,
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
};

#[derive(Debug, Clone, Default)]
pub struct WifiInfo {
    pub ssid: String,
    pub signal_pct: u32,
}

/// Sends a single ICMP echo request to an IPv4 address (e.g. "1.1.1.1") and returns RTT in ms.
pub fn ping_ipv4_ms(target: &str) -> Option<u32> {
    let ip = Ipv4Addr::from_str(target.trim()).ok()?;
    let addr = u32::from_ne_bytes(ip.octets());

    unsafe {
        let handle = IcmpCreateFile().ok()?;
        let payload = b"netbar";
        let reply_size = std::mem::size_of::<ICMP_ECHO_REPLY>() + payload.len() + 16;
        let mut reply_buf = vec![0u8; reply_size];

        let count = IcmpSendEcho(
            handle,
            addr,
            payload.as_ptr() as *const _,
            payload.len() as u16,
            None,
            reply_buf.as_mut_ptr() as *mut _,
            reply_size as u32,
            1000,
        );

        let _ = IcmpCloseHandle(handle);

        if count == 0 {
            return None;
        }
        let reply = &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY);
        if reply.Status == IP_SUCCESS {
            Some(reply.RoundTripTime)
        } else {
            None
        }
    }
}

/// Queries Windows WLAN API for the currently connected Wi-Fi SSID and signal strength (%).
pub fn get_wifi_info() -> Option<WifiInfo> {
    unsafe {
        let mut neg_ver = 0u32;
        let mut handle = windows::Win32::Foundation::HANDLE::default();
        if WlanOpenHandle(2, None, &mut neg_ver, &mut handle) != ERROR_SUCCESS.0 {
            return None;
        }

        let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        let res = WlanEnumInterfaces(handle, None, &mut list_ptr);
        if res != ERROR_SUCCESS.0 || list_ptr.is_null() {
            let _ = WlanCloseHandle(handle, None);
            return None;
        }

        let mut result = None;
        let count = (*list_ptr).dwNumberOfItems as usize;
        let ifaces = std::slice::from_raw_parts((*list_ptr).InterfaceInfo.as_ptr(), count);

        for iface in ifaces {
            if iface.isState != wlan_interface_state_connected {
                continue;
            }
            let mut data_size = 0u32;
            let mut data_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let qres = WlanQueryInterface(
                handle,
                &iface.InterfaceGuid,
                wlan_intf_opcode_current_connection,
                None,
                &mut data_size,
                &mut data_ptr,
                None,
            );
            if qres == ERROR_SUCCESS.0 && !data_ptr.is_null() {
                let attrs = &*(data_ptr as *const WLAN_CONNECTION_ATTRIBUTES);
                let ssid_len = (attrs.wlanAssociationAttributes.dot11Ssid.uSSIDLength as usize)
                    .min(attrs.wlanAssociationAttributes.dot11Ssid.ucSSID.len());
                let ssid_bytes = &attrs.wlanAssociationAttributes.dot11Ssid.ucSSID[..ssid_len];
                let ssid = String::from_utf8_lossy(ssid_bytes).trim().to_string();
                let signal_pct = attrs.wlanAssociationAttributes.wlanSignalQuality;
                WlanFreeMemory(data_ptr);
                if !ssid.is_empty() {
                    result = Some(WifiInfo { ssid, signal_pct });
                    break;
                }
            } else if !data_ptr.is_null() {
                WlanFreeMemory(data_ptr);
            }
        }

        WlanFreeMemory(list_ptr as *mut _);
        let _ = WlanCloseHandle(handle, None);
        result
    }
}

/// Fetches the public IPv4 address from api.ipify.org via WinHTTP (3s timeout).
pub fn fetch_public_ip() -> Option<String> {
    unsafe {
        let session = WinHttpOpen(
            w!("NetBar/1.0"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(session, 3000, 3000, 3000, 3000);

        let connect = WinHttpConnect(session, w!("api.ipify.org"), 443, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let request = WinHttpOpenRequest(
            connect,
            w!("GET"),
            w!("/"),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let ok = WinHttpSendRequest(request, None, None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(request, std::ptr::null_mut()).is_ok();

        let mut ip = None;
        if ok {
            let mut buf = [0u8; 64];
            let mut read = 0u32;
            if WinHttpReadData(
                request,
                buf.as_mut_ptr() as *mut _,
                buf.len() as u32,
                &mut read,
            )
            .is_ok()
                && read > 0
            {
                let text = String::from_utf8_lossy(&buf[..read as usize])
                    .trim()
                    .to_string();
                if Ipv4Addr::from_str(&text).is_ok() {
                    ip = Some(text);
                }
            }
        }

        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);
        ip
    }
}
