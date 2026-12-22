//! Win32 Registry and Hardware API wrappers for Windows target.

#[cfg(windows)]
pub mod ffi {
    pub const HKEY_LOCAL_MACHINE: isize = 0x80000002_u32 as i32 as isize;
    pub const HKEY_CURRENT_USER: isize = 0x80000001_u32 as i32 as isize;

    pub const KEY_READ: u32 = 0x20019;
    pub const REG_SZ: u32 = 1;
    pub const REG_EXPAND_SZ: u32 = 2;
    pub const REG_DWORD: u32 = 4;
    pub const REG_QWORD: u32 = 11;
    const ERROR_MORE_DATA: i32 = 234;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct PROCESS_BASIC_INFORMATION {
        _Reserved1: isize,
        _PebBaseAddress: usize,
        _Reserved2: [usize; 2],
        _UniqueProcessId: usize,
        InheritedFromUniqueProcessId: usize,
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    pub struct MEMORYSTATUSEX {
        pub dwLength: u32,
        pub dwMemoryLoad: u32,
        pub ullTotalPhys: u64,
        pub ullAvailPhys: u64,
        pub ullTotalPageFile: u64,
        pub ullAvailPageFile: u64,
        pub ullTotalVirtual: u64,
        pub ullAvailVirtual: u64,
        pub ullAvailExtendedVirtual: u64,
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    pub struct SYSTEM_POWER_STATUS {
        pub ACLineStatus: u8,
        pub BatteryFlag: u8,
        pub BatteryLifePercent: u8,
        pub SystemStatusFlag: u8,
        pub BatteryLifeTime: u32,
        pub BatteryFullLifeTime: u32,
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    pub struct SYSTEMTIME {
        pub wYear: u16,
        pub wMonth: u16,
        pub wDayOfWeek: u16,
        pub wDay: u16,
        pub wHour: u16,
        pub wMinute: u16,
        pub wSecond: u16,
        pub wMilliseconds: u16,
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    pub struct TIME_ZONE_INFORMATION {
        pub Bias: i32,
        pub StandardName: [u16; 32],
        pub StandardDate: SYSTEMTIME,
        pub StandardBias: i32,
        pub DaylightName: [u16; 32],
        pub DaylightDate: SYSTEMTIME,
        pub DaylightBias: i32,
    }

    #[allow(non_snake_case)]
    #[link(name = "advapi32")]
    unsafe extern "system" {
        pub fn RegOpenKeyExW(
            hKey: isize,
            lpSubKey: *const u16,
            ulOptions: u32,
            samDesired: u32,
            phkResult: *mut isize,
        ) -> i32;

        pub fn RegQueryValueExW(
            hKey: isize,
            lpValueName: *const u16,
            lpReserved: *const u32,
            lpType: *mut u32,
            lpData: *mut u8,
            lpcbData: *mut u32,
        ) -> i32;

        pub fn RegEnumKeyExW(
            hKey: isize,
            dwIndex: u32,
            lpName: *mut u16,
            lpcchName: *mut u32,
            lpReserved: *const u32,
            lpClass: *mut u16,
            lpcchClass: *mut u32,
            lpftLastWriteTime: *mut u64,
        ) -> i32;

        pub fn RegCloseKey(hKey: isize) -> i32;
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    pub struct PROCESSENTRY32W {
        pub dwSize: u32,
        pub cntUsage: u32,
        pub th32ProcessID: u32,
        pub th32DefaultHeapID: usize,
        pub th32ModuleID: u32,
        pub cntThreads: u32,
        pub th32ParentProcessID: u32,
        pub pcPriClassBase: i32,
        pub dwFlags: u32,
        pub szExeFile: [u16; 260],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetTickCount64() -> u64;
        pub fn GlobalMemoryStatusEx(lpBuffer: *mut MEMORYSTATUSEX) -> i32;
        pub fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
        pub fn GetLogicalDrives() -> u32;
        pub fn GetDriveTypeW(lpRootPathName: *const u16) -> u32;
        pub fn GetSystemPowerStatus(lpSystemPowerStatus: *mut SYSTEM_POWER_STATUS) -> i32;
        pub fn GetTimeZoneInformation(lpTimeZoneInformation: *mut TIME_ZONE_INFORMATION) -> u32;
        pub fn GetVolumeInformationW(
            lpRootPathName: *const u16,
            lpVolumeNameBuffer: *mut u16,
            nVolumeNameSize: u32,
            lpVolumeSerialNumber: *mut u32,
            lpMaximumComponentLength: *mut u32,
            lpFileSystemFlags: *mut u32,
            lpFileSystemNameBuffer: *mut u16,
            nFileSystemNameSize: u32,
        ) -> i32;
        pub fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> isize;
        pub fn Process32FirstW(hSnapshot: isize, lppe: *mut PROCESSENTRY32W) -> i32;
        pub fn Process32NextW(hSnapshot: isize, lppe: *mut PROCESSENTRY32W) -> i32;
        pub fn GetCurrentProcess() -> isize;
        pub fn GetCurrentProcessId() -> u32;
        pub fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
        pub fn QueryFullProcessImageNameW(
            hProcess: isize,
            dwFlags: u32,
            lpExeName: *mut u16,
            lpdwSize: *mut u32,
        ) -> i32;
        pub fn CloseHandle(hObject: isize) -> i32;
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(
            ProcessHandle: isize,
            ProcessInformationClass: u32,
            ProcessInformation: *mut u8,
            ProcessInformationLength: u32,
            ReturnLength: *mut u32,
        ) -> i32;
    }

    /// Invokes `f` with a null-terminated UTF-16 pointer, avoiding heap allocation for short strings.
    pub fn with_wide_str<T>(s: &str, f: impl FnOnce(*const u16) -> T) -> T {
        let mut stack_buf = [0u16; 260];
        let mut len = 0usize;
        let mut overflow = false;
        for unit in s.encode_utf16() {
            if len + 1 >= stack_buf.len() {
                overflow = true;
                break;
            }
            stack_buf[len] = unit;
            len += 1;
        }
        if !overflow {
            stack_buf[len] = 0;
            return f(stack_buf.as_ptr());
        }
        let wide: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
        f(wide.as_ptr())
    }

    pub fn reg_open_key(root: isize, subkey: &str) -> Option<isize> {
        let mut hkey: isize = 0;
        // SAFETY: with_wide_str provides a valid null-terminated UTF-16 subkey string and hkey is a valid out-pointer.
        let res = with_wide_str(subkey, |subkey_w| unsafe {
            RegOpenKeyExW(root, subkey_w, 0, KEY_READ, &mut hkey)
        });
        if res == 0 && hkey != 0 {
            Some(hkey)
        } else {
            None
        }
    }

    pub fn reg_close_key(hkey: isize) {
        // SAFETY: hkey is a valid open registry handle to close.
        unsafe {
            RegCloseKey(hkey);
        }
    }

    fn decode_reg_string(val_type: u32, words_buf: &[u16], data_size: u32) -> Option<String> {
        if val_type == REG_SZ || val_type == REG_EXPAND_SZ {
            let words = (data_size as usize) / 2;
            let s = String::from_utf16_lossy(&words_buf[..words.min(words_buf.len())]);
            Some(s.trim_matches('\0').trim().to_string())
        } else if val_type == REG_DWORD && data_size >= 4 {
            // SAFETY: words_buf contains at least 2 u16 words (4 bytes) initialized by RegQueryValueExW.
            let bytes = unsafe { std::slice::from_raw_parts(words_buf.as_ptr() as *const u8, 4) };
            let val = u32::from_ne_bytes(bytes.try_into().ok()?);
            Some(val.to_string())
        } else {
            None
        }
    }

    pub fn reg_query_string(hkey: isize, value_name: &str) -> Option<String> {
        with_wide_str(value_name, |val_w| {
            let mut val_type: u32 = 0;
            let mut stack_buf = [0u16; 256];
            let mut data_size = (stack_buf.len() * 2) as u32;

            // SAFETY: RegQueryValueExW writes at most stack_buf.len() * 2 bytes into aligned u16 storage.
            let res = unsafe {
                RegQueryValueExW(
                    hkey,
                    val_w,
                    std::ptr::null(),
                    &mut val_type,
                    stack_buf.as_mut_ptr() as *mut u8,
                    &mut data_size,
                )
            };
            if res == 0 {
                return decode_reg_string(val_type, &stack_buf, data_size);
            }
            if res != ERROR_MORE_DATA || data_size == 0 {
                return None;
            }

            let u16_count = (data_size as usize).div_ceil(2);
            let mut buffer: Vec<u16> = vec![0u16; u16_count];
            // SAFETY: buffer has at least data_size bytes allocated and is 2-byte aligned.
            let res = unsafe {
                RegQueryValueExW(
                    hkey,
                    val_w,
                    std::ptr::null(),
                    &mut val_type,
                    buffer.as_mut_ptr() as *mut u8,
                    &mut data_size,
                )
            };
            if res != 0 {
                return None;
            }
            decode_reg_string(val_type, &buffer, data_size)
        })
    }

    pub fn reg_query_u32(hkey: isize, value_name: &str) -> Option<u32> {
        let mut val_type: u32 = 0;
        let mut data_size: u32 = 4;
        let mut data: u32 = 0;

        // SAFETY: with_wide_str provides a valid null-terminated UTF-16 value name and data holds 4 bytes.
        let res = with_wide_str(value_name, |val_w| unsafe {
            RegQueryValueExW(
                hkey,
                val_w,
                std::ptr::null(),
                &mut val_type,
                &mut data as *mut u32 as *mut u8,
                &mut data_size,
            )
        });
        if res == 0 {
            if val_type == REG_DWORD {
                Some(data)
            } else if val_type == REG_SZ {
                let s = reg_query_string(hkey, value_name)?;
                s.parse::<u32>().ok()
            } else {
                None
            }
        } else {
            None
        }
    }

    pub fn reg_query_u64(hkey: isize, value_name: &str) -> Option<u64> {
        let mut val_type: u32 = 0;
        let mut data_size: u32 = 8;
        let mut data: u64 = 0;

        // SAFETY: with_wide_str provides a valid null-terminated UTF-16 value name and data holds 8 bytes.
        let res = with_wide_str(value_name, |val_w| unsafe {
            RegQueryValueExW(
                hkey,
                val_w,
                std::ptr::null(),
                &mut val_type,
                &mut data as *mut u64 as *mut u8,
                &mut data_size,
            )
        });
        if res == 0 {
            if val_type == REG_QWORD {
                Some(data)
            } else if val_type == REG_DWORD {
                Some(data as u32 as u64)
            } else if val_type == REG_SZ {
                let s = reg_query_string(hkey, value_name)?;
                s.parse::<u64>().ok()
            } else {
                None
            }
        } else {
            None
        }
    }

    pub fn reg_read_string(root: isize, subkey: &str, value_name: &str) -> Option<String> {
        let hkey = reg_open_key(root, subkey)?;
        let val = reg_query_string(hkey, value_name);
        reg_close_key(hkey);
        val
    }

    pub fn reg_read_u32(root: isize, subkey: &str, value_name: &str) -> Option<u32> {
        let hkey = reg_open_key(root, subkey)?;
        let val = reg_query_u32(hkey, value_name);
        reg_close_key(hkey);
        val
    }

    pub fn reg_read_u64(root: isize, subkey: &str, value_name: &str) -> Option<u64> {
        let hkey = reg_open_key(root, subkey)?;
        let val = reg_query_u64(hkey, value_name);
        reg_close_key(hkey);
        val
    }

    pub fn reg_enum_subkeys(root: isize, subkey: &str) -> Vec<String> {
        let Some(hkey) = reg_open_key(root, subkey) else {
            return Vec::new();
        };

        let mut subkeys = Vec::new();
        let mut index = 0;
        let mut name_buf = vec![0u16; 256];

        loop {
            let mut name_len = name_buf.len() as u32;
            // SAFETY: RegEnumKeyExW writes the subkey name into allocated buffer of name_buf.len() capacity.
            let res = unsafe {
                RegEnumKeyExW(
                    hkey,
                    index,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if res != 0 {
                break;
            }
            let s = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let clean = s.trim().to_string();
            if !clean.is_empty() {
                subkeys.push(clean);
            }
            index += 1;
        }

        reg_close_key(hkey);
        subkeys
    }

    fn read_parent_pid(h_proc: isize) -> Option<u32> {
        // SAFETY: pbi is a zero-initialized PROCESS_BASIC_INFORMATION struct passed with its exact byte size.
        let mut pbi = unsafe { std::mem::zeroed::<PROCESS_BASIC_INFORMATION>() };
        let mut ret_len = 0u32;
        // SAFETY: NtQueryInformationProcess(ProcessBasicInformation = 0) writes PROCESS_BASIC_INFORMATION into pbi.
        let status = unsafe {
            NtQueryInformationProcess(
                h_proc,
                0,
                &mut pbi as *mut PROCESS_BASIC_INFORMATION as *mut u8,
                std::mem::size_of::<PROCESS_BASIC_INFORMATION>() as u32,
                &mut ret_len,
            )
        };
        if status == 0 {
            Some(pbi.InheritedFromUniqueProcessId as u32)
        } else {
            None
        }
    }

    fn read_process_basename(h_proc: isize) -> Option<String> {
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        // SAFETY: QueryFullProcessImageNameW writes at most `len` UTF-16 code units into `buf`.
        if unsafe { QueryFullProcessImageNameW(h_proc, 0, buf.as_mut_ptr(), &mut len) } == 0
            || len == 0
        {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let base = full.rsplit(['\\', '/']).next().unwrap_or(&full);
        if base.is_empty() {
            None
        } else {
            Some(base.to_string())
        }
    }

    fn snapshot_parent_chain_from(start_pid: u32, max_depth: usize) -> Vec<(u32, String)> {
        let mut chain = Vec::new();
        if max_depth == 0 {
            return chain;
        }
        // SAFETY: CreateToolhelp32Snapshot takes a snapshot of all active processes; 0 indicates current process.
        let h_snap = unsafe { CreateToolhelp32Snapshot(0x00000002, 0) };
        if h_snap == 0 || h_snap == -1 {
            return chain;
        }

        let mut processes = std::collections::HashMap::new();
        // SAFETY: PROCESSENTRY32W is a POD Win32 struct that is safe to zero-initialize before passing to Process32FirstW.
        let mut entry = unsafe { std::mem::zeroed::<PROCESSENTRY32W>() };
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        // SAFETY: h_snap is a valid snapshot handle and entry has dwSize properly initialized.
        if unsafe { Process32FirstW(h_snap, &mut entry) } != 0 {
            loop {
                let name_len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&entry.szExeFile[..name_len]);
                processes.insert(entry.th32ProcessID, (entry.th32ParentProcessID, exe_name));

                // SAFETY: h_snap is a valid snapshot handle and entry is valid mutable reference.
                if unsafe { Process32NextW(h_snap, &mut entry) } == 0 {
                    break;
                }
            }
        }
        // SAFETY: h_snap is a valid Win32 handle.
        unsafe { CloseHandle(h_snap) };

        let mut curr_pid = start_pid;
        for _ in 0..max_depth {
            if let Some(&(ppid, ref name)) = processes.get(&curr_pid) {
                if ppid == 0 || ppid == curr_pid {
                    break;
                }
                chain.push((ppid, name.clone()));
                curr_pid = ppid;
            } else {
                break;
            }
        }
        chain
    }

    /// Walks up to `max_depth` direct ancestor processes using O(depth) `NtQueryInformationProcess`
    /// queries (stopping as soon as `visitor` returns `Some`), with snapshot fallback if a handle cannot be opened.
    pub fn find_in_parent_process_chain<T>(
        max_depth: usize,
        mut visitor: impl FnMut(u32, &str) -> Option<T>,
    ) -> Option<T> {
        if max_depth == 0 {
            return None;
        }
        // SAFETY: GetCurrentProcess and GetCurrentProcessId have no safety preconditions.
        let mut curr_pid = unsafe { GetCurrentProcessId() };
        // SAFETY: GetCurrentProcess returns a valid pseudo-handle for the calling process.
        let Some(mut next_ppid) = read_parent_pid(unsafe { GetCurrentProcess() }) else {
            for (pid, name) in snapshot_parent_chain_from(curr_pid, max_depth) {
                if let Some(found) = visitor(pid, &name) {
                    return Some(found);
                }
            }
            return None;
        };

        for remaining in (1..=max_depth).rev() {
            if next_ppid == 0 || next_ppid == curr_pid {
                break;
            }
            // SAFETY: OpenProcess with PROCESS_QUERY_LIMITED_INFORMATION is safe for querying metadata on next_ppid.
            let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, next_ppid) };
            if h == 0 || h == -1 {
                for (pid, name) in snapshot_parent_chain_from(curr_pid, remaining) {
                    if let Some(found) = visitor(pid, &name) {
                        return Some(found);
                    }
                }
                break;
            }
            let name = read_process_basename(h);
            let grandparent = read_parent_pid(h);
            // SAFETY: h is a valid OpenProcess handle.
            unsafe { CloseHandle(h) };

            if let Some(ref exe_name) = name {
                if let Some(found) = visitor(next_ppid, exe_name) {
                    return Some(found);
                }
            }
            let Some(gp) = grandparent else {
                for (pid, snap_name) in snapshot_parent_chain_from(next_ppid, remaining - 1) {
                    if let Some(found) = visitor(pid, &snap_name) {
                        return Some(found);
                    }
                }
                break;
            };
            curr_pid = next_ppid;
            next_ppid = gp;
        }
        None
    }

    pub fn get_parent_process_chain(max_depth: usize) -> Vec<(u32, String)> {
        let mut chain = Vec::new();
        let _: Option<()> = find_in_parent_process_chain(max_depth, |pid, name| {
            chain.push((pid, name.to_string()));
            None
        });
        chain
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::ffi;

    #[test]
    fn test_nt_parent_process_chain_returns_ancestors() {
        let chain = ffi::get_parent_process_chain(5);
        assert!(!chain.is_empty());
        assert!(
            chain
                .iter()
                .all(|(pid, name)| *pid != 0 && !name.is_empty())
        );
    }

    #[test]
    fn test_find_in_parent_process_chain_stops_early() {
        let mut visited = 0usize;
        let found = ffi::find_in_parent_process_chain(5, |pid, _name| {
            visited += 1;
            Some(pid)
        });
        assert!(found.is_some());
        assert_eq!(visited, 1);
    }
}
