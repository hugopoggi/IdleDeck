use tauri::{AppHandle, Manager};

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::c_void;
    use std::thread;
    use std::time::Duration;
    use windows::core::{w, GUID, HSTRING};
    use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, WPARAM};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        VIRTUAL_KEY, VK_CONTROL, VK_D, VK_LWIN,
    };
    use windows::Win32::UI::Shell::{IVirtualDesktopManager, ShellExecuteW, VirtualDesktopManager};
    use windows::Win32::UI::WindowsAndMessaging::{
        SendNotifyMessageW, HWND_BROADCAST, SW_SHOWNORMAL, WM_SYSCOMMAND,
    };

    fn read_desktop_guids() -> Vec<GUID> {
        unsafe {
            let subkey = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops");
            let value = w!("VirtualDesktopIDs");

            let mut size: u32 = 0;
            let status = RegGetValueW(
                HKEY_CURRENT_USER,
                subkey,
                value,
                RRF_RT_REG_BINARY,
                None,
                None,
                Some(&mut size),
            );
            if status != ERROR_SUCCESS || size < 16 {
                return Vec::new();
            }

            let mut buf = vec![0u8; size as usize];
            let status = RegGetValueW(
                HKEY_CURRENT_USER,
                subkey,
                value,
                RRF_RT_REG_BINARY,
                None,
                Some(buf.as_mut_ptr() as *mut c_void),
                Some(&mut size),
            );
            if status != ERROR_SUCCESS {
                return Vec::new();
            }

            let count = (size as usize) / 16;
            let mut guids = Vec::with_capacity(count);
            for i in 0..count {
                let c = &buf[i * 16..(i + 1) * 16];
                guids.push(GUID::from_values(
                    u32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                    u16::from_le_bytes([c[4], c[5]]),
                    u16::from_le_bytes([c[6], c[7]]),
                    [c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]],
                ));
            }
            guids
        }
    }

    fn key_event(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if key_up {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn create_second_desktop() {
        let inputs = [
            key_event(VK_LWIN, false),
            key_event(VK_CONTROL, false),
            key_event(VK_D, false),
            key_event(VK_D, true),
            key_event(VK_CONTROL, true),
            key_event(VK_LWIN, true),
        ];
        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    pub fn move_hwnd_to_desktop(hwnd_raw: isize, target_index: usize) -> Result<(), String> {
        let mut guids = read_desktop_guids();

        if target_index >= guids.len() {
            create_second_desktop();
            for _ in 0..15 {
                thread::sleep(Duration::from_millis(120));
                guids = read_desktop_guids();
                if target_index < guids.len() {
                    break;
                }
            }
        }

        let target_guid = *guids
            .get(target_index)
            .ok_or_else(|| "Não foi possível localizar a 2ª área de trabalho".to_string())?;

        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let did_init = hr.is_ok();

            let result = (|| -> Result<(), String> {
                let manager: IVirtualDesktopManager =
                    CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL)
                        .map_err(|e| format!("Erro COM VirtualDesktopManager: {}", e))?;

                let hwnd = HWND(hwnd_raw as *mut c_void);
                manager
                    .MoveWindowToDesktop(hwnd, &target_guid)
                    .map_err(|e| format!("Erro ao mover janela de área: {}", e))?;
                Ok(())
            })();

            if did_init {
                CoUninitialize();
            }

            result
        }
    }

    pub fn set_keep_awake(active: bool) {
        unsafe {
            if active {
                let _ = SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
            } else {
                let _ = SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }

    pub fn open_url_in_browser(url: &str) -> Result<(), String> {
        unsafe {
            let res = ShellExecuteW(
                HWND::default(),
                w!("open"),
                &HSTRING::from(url),
                None,
                None,
                SW_SHOWNORMAL,
            );
            if (res.0 as isize) > 32 {
                Ok(())
            } else {
                Err(format!(
                    "Falha ao abrir navegador (código {})",
                    res.0 as isize
                ))
            }
        }
    }

    pub fn turn_off_monitor() {
        thread::spawn(|| {
            thread::sleep(Duration::from_millis(900));
            unsafe {
                const SC_MONITORPOWER: usize = 0xF170;
                let _ = SendNotifyMessageW(
                    HWND_BROADCAST,
                    WM_SYSCOMMAND,
                    WPARAM(SC_MONITORPOWER),
                    LPARAM(2),
                );
            }
        });
    }

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    extern "system" {
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> isize;
        fn Process32FirstW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
        fn CloseHandle(h_object: isize) -> i32;
        fn K32GetProcessMemoryInfo(
            process: isize,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }

    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }

    pub fn get_system_memory() -> (u64, u64, u32) {
        unsafe {
            let mut status: MemoryStatusEx = std::mem::zeroed();
            status.dw_length = std::mem::size_of::<MemoryStatusEx>() as u32;
            if GlobalMemoryStatusEx(&mut status) != 0 {
                let total_mb = status.ull_total_phys / (1024 * 1024);
                let avail_mb = status.ull_avail_phys / (1024 * 1024);
                let used_mb = total_mb.saturating_sub(avail_mb);
                return (used_mb, total_mb, status.dw_memory_load);
            }
        }
        (0, 0, 0)
    }

    pub fn get_total_memory_mb() -> u64 {
        const TH32CS_SNAPPROCESS: u32 = 0x00000002;
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const INVALID_HANDLE_VALUE: isize = -1;

        let root_pid = std::process::id();
        let mut children_map: std::collections::HashMap<u32, Vec<u32>> =
            std::collections::HashMap::new();

        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap != INVALID_HANDLE_VALUE && snap != 0 {
                let mut entry: ProcessEntry32W = std::mem::zeroed();
                entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;

                if Process32FirstW(snap, &mut entry) != 0 {
                    loop {
                        children_map
                            .entry(entry.th32_parent_process_id)
                            .or_default()
                            .push(entry.th32_process_id);
                        if Process32NextW(snap, &mut entry) == 0 {
                            break;
                        }
                    }
                }
                CloseHandle(snap);
            }
        }

        let mut pids = Vec::new();
        let mut stack = vec![root_pid];
        let mut visited = std::collections::HashSet::new();
        while let Some(pid) = stack.pop() {
            if visited.insert(pid) {
                pids.push(pid);
                if let Some(kids) = children_map.get(&pid) {
                    for &k in kids {
                        stack.push(k);
                    }
                }
            }
        }

        let mut total_bytes: u64 = 0;
        for pid in pids {
            unsafe {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if handle != 0 {
                    let mut pmc: ProcessMemoryCounters = std::mem::zeroed();
                    pmc.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
                    if K32GetProcessMemoryInfo(handle, &mut pmc, pmc.cb) != 0 {
                        total_bytes += pmc.working_set_size as u64;
                    }
                    CloseHandle(handle);
                }
            }
        }

        total_bytes / (1024 * 1024)
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    pub fn move_hwnd_to_desktop(_hwnd_raw: isize, _target_index: usize) -> Result<(), String> {
        Ok(())
    }
    pub fn set_keep_awake(_active: bool) {}
    pub fn open_url_in_browser(url: &str) -> Result<(), String> {
        unsafe {
            let res = ShellExecuteW(
                HWND::default(),
                w!("open"),
                &HSTRING::from(url),
                None,
                None,
                SW_SHOWNORMAL,
            );
            if (res.0 as isize) > 32 {
                Ok(())
            } else {
                Err(format!(
                    "Falha ao abrir navegador (código {})",
                    res.0 as isize
                ))
            }
        }
    }

    pub fn turn_off_monitor() {}
    pub fn get_total_memory_mb() -> u64 {
        0
    }
    pub fn get_system_memory() -> (u64, u64, u32) {
        (0, 0, 0)
    }
    pub fn open_url_in_browser(_url: &str) -> Result<(), String> {
        Err("Não suportado neste sistema".to_string())
    }
}

pub fn move_main_window_to_desktop(app: &AppHandle, target_index: usize) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let window = app
            .get_window("main")
            .ok_or_else(|| "Janela principal não encontrada".to_string())?;
        let hwnd_raw = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        platform::move_hwnd_to_desktop(hwnd_raw, target_index)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, target_index);
        Ok(())
    }
}

pub fn set_keep_awake(active: bool) {
    platform::set_keep_awake(active);
}

pub fn turn_off_monitor() {
    platform::turn_off_monitor();
}

pub fn get_total_memory_mb() -> u64 {
    platform::get_total_memory_mb()
}

pub fn get_system_memory() -> (u64, u64, u32) {
    platform::get_system_memory()
}

pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    platform::open_url_in_browser(url)
}
