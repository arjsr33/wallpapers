use super::*;
use std::{
    ffi::OsStr,
    os::windows::ffi::{OsStrExt, OsStringExt},
    ptr::{null, null_mut},
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize,
        },
        UI::Shell::{DesktopWallpaper, IDesktopWallpaper},
    },
    core::{Interface, PCWSTR, PWSTR},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, WPARAM},
    Storage::FileSystem::GetDiskFreeSpaceExW,
    System::{LibraryLoader::GetModuleHandleW, Power::*, ProcessStatus::*, Threading::*},
    UI::{Shell::*, WindowsAndMessaging::*},
};
fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub fn autostart_exists() -> bool {
    command("reg.exe")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "BingWallpapersDaily",
        ])
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn autostart(on: bool) -> Result<()> {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let value = "BingWallpapersDaily";
    let mut reg = command("reg.exe");
    if on {
        let exe = env::current_exe()?.display().to_string();
        ensure!(!exe.contains(['\n', '\r', '\0']), "Invalid executable path");
        let entry = format!("\"{exe}\" --background");
        ensure!(
            entry.encode_utf16().count() <= 1024,
            "Move the EXE to a shorter path."
        );
        reg.args(["add", key, "/v", value, "/t", "REG_SZ", "/d", &entry, "/f"]);
    } else {
        if !autostart_exists() {
            return Ok(());
        }
        reg.args(["delete", key, "/v", value, "/f"]);
    }
    ensure!(
        reg.output()?.status.success(),
        "Cannot change Windows login settings"
    );
    Ok(())
}

pub fn free_space(path: &Path) -> Option<u64> {
    let target = wide(path);
    let mut avail: u64 = 0;
    // SAFETY: target is NUL-terminated UTF-16 and avail points to valid writable storage.
    let ok = unsafe { GetDiskFreeSpaceExW(target.as_ptr(), &mut avail, null_mut(), null_mut()) };
    (ok != 0).then_some(avail)
}

pub fn launcher_conflict() -> Option<String> {
    None
}

struct Apartment;
impl Apartment {
    fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
struct ShellString(PWSTR);
impl Drop for ShellString {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.0.cast())) }
    }
}

pub fn pick(start: &Path) -> Result<Option<PathBuf>> {
    use windows::Win32::{Foundation::ERROR_CANCELLED, UI::Shell as shell};
    let _com = Apartment::new()?;
    unsafe {
        let dialog: shell::IFileOpenDialog =
            CoCreateInstance(&shell::FileOpenDialog, None, CLSCTX_ALL)?;
        dialog.SetTitle(windows::core::w!("Choose wallpaper folder"))?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | shell::FOS_PICKFOLDERS
                | shell::FOS_FORCEFILESYSTEM
                | shell::FOS_PATHMUSTEXIST,
        )?;
        if start.is_absolute()
            && let Ok(folder) = shell::SHCreateItemFromParsingName::<_, _, shell::IShellItem>(
                PCWSTR(wide(start).as_ptr()),
                None,
            )
        {
            // A removed / offline initial directory must not block browsing.
            let _ = dialog.SetFolder(&folder);
        }
        if let Err(e) = dialog.Show(None) {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(None);
            }
            return Err(e.into());
        }
        let path = ShellString(
            dialog
                .GetResult()?
                .GetDisplayName(shell::SIGDN_FILESYSPATH)?,
        );
        ensure!(!path.0.is_null(), "Choose a filesystem folder");
        Ok(Some(std::ffi::OsString::from_wide(path.0.as_wide()).into()))
    }
}
pub fn battery() -> bool {
    unsafe {
        let mut p = SYSTEM_POWER_STATUS::default();
        GetSystemPowerStatus(&mut p) != 0 && p.ACLineStatus == 0
    }
}
// Give free blocks in the low-fragmentation heaps back after a burst of
// decoding. This is best-effort and leaves live working-set pages alone.
pub fn trim_heap() {
    use windows_sys::Win32::System::{
        Memory::{HeapOptimizeResources, HeapSetInformation},
        SystemServices::{
            HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
        },
    };
    let info = HEAP_OPTIMIZE_RESOURCES_INFORMATION {
        Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION,
        Flags: 0,
    };
    // SAFETY: null targets the process heaps and info lives through the call.
    unsafe {
        HeapSetInformation(
            null_mut(),
            HeapOptimizeResources,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of_val(&info),
        );
    }
}

pub fn memory(pid: u32) -> Option<(u64, u64)> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut info = PROCESS_MEMORY_COUNTERS::default();
        let ok = GetProcessMemoryInfo(
            h,
            &mut info,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as _,
        );
        CloseHandle(h);
        (ok != 0).then_some((info.WorkingSetSize as u64, info.PeakWorkingSetSize as u64))
    }
}
pub fn same_process(pid: u32) -> bool {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut buf = [0u16; 2048];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        ok != 0
            && env::current_exe().is_ok_and(|p| {
                p.to_string_lossy()
                    .eq_ignore_ascii_case(&String::from_utf16_lossy(&buf[..n as usize]))
            })
    }
}
pub fn screens() -> Result<Vec<Screen>> {
    let count = unsafe { GetSystemMetrics(SM_CMONITORS) }.max(1);
    Ok(vec![
        Screen {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        count as usize
    ])
}
pub fn set_desktop(paths: &[PathBuf], _screens: &[Screen]) -> Result<()> {
    if paths.len() == 1 {
        let mut path = wide(&paths[0]);
        ensure!(
            unsafe {
                SystemParametersInfoW(
                    SPI_SETDESKWALLPAPER,
                    0,
                    path.as_mut_ptr().cast(),
                    SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                )
            } != 0,
            "Windows couldn't change the background"
        );
        return Ok(());
    }
    let _com = Apartment::new()?;
    unsafe {
        let api: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let mut active = 0;
        let mut failures = Vec::new();
        for i in 0..api.GetMonitorDevicePathCount()? {
            let mut apply = || -> Result<()> {
                let id = ShellString(api.GetMonitorDevicePathAt(i)?);
                ensure!(!id.0.is_null(), "Missing monitor ID");
                let monitor = PCWSTR(id.0.0);
                let mut rect = windows::Win32::Foundation::RECT::default();
                // The generated wrapper erases S_FALSE (detached output).
                let status = (api.vtable().GetMonitorRECT)(api.as_raw(), monitor, &mut rect);
                status.ok()?;
                if status == windows::Win32::Foundation::S_FALSE
                    || rect.right <= rect.left
                    || rect.bottom <= rect.top
                {
                    return Ok(());
                }
                let path = wide(&paths[active % paths.len()]);
                active += 1;
                api.SetWallpaper(monitor, PCWSTR(path.as_ptr()))?;
                Ok(())
            };
            if let Err(e) = apply() {
                failures.push(format!("Monitor {} · {e}", i + 1));
            }
        }
        ensure!(failures.is_empty(), "{}", failures.join(", "));
        ensure!(active > 0, "No active monitors found");
    }
    Ok(())
}
const TRAY: u32 = WM_APP + 1;
unsafe extern "system" fn event(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == TRAY {
            match l as u32 {
                WM_LBUTTONDBLCLK => {
                    let _ = launch("");
                }
                WM_RBUTTONUP | WM_LBUTTONUP => {
                    let menu = CreatePopupMenu();
                    if menu.is_null() {
                        return 0;
                    }
                    for (i, (label, _)) in TRAY_MENU.iter().enumerate() {
                        if AppendMenuW(menu, MF_STRING, i + 1, wide(label).as_ptr()) == 0 {
                            DestroyMenu(menu);
                            return 0;
                        }
                    }
                    let mut pos = POINT::default();
                    GetCursorPos(&mut pos);
                    SetForegroundWindow(hwnd);
                    let choice = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pos.x,
                        pos.y,
                        0,
                        hwnd,
                        null(),
                    );
                    PostMessageW(hwnd, WM_NULL, 0, 0);
                    DestroyMenu(menu);
                    if choice > 0 && choice as usize <= TRAY_MENU.len() {
                        let _ = launch(TRAY_MENU[choice as usize - 1].1);
                    }
                }
                _ => {}
            }
            return 0;
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

struct TrayGuard {
    hwnd: HWND,
    instance: windows_sys::Win32::Foundation::HINSTANCE,
    class: Vec<u16>,
    icon_added: bool,
    timer: usize,
    data: NOTIFYICONDATAW,
}
impl Drop for TrayGuard {
    fn drop(&mut self) {
        unsafe {
            if self.timer != 0 {
                KillTimer(self.hwnd, self.timer);
            }
            if self.icon_added {
                Shell_NotifyIconW(NIM_DELETE, &self.data);
            }
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
            UnregisterClassW(self.class.as_ptr(), self.instance);
        }
    }
}

pub fn tray() -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("WallpapersTray");
        let wc = WNDCLASSW {
            lpszClassName: class.as_ptr(),
            hInstance: instance,
            lpfnWndProc: Some(event),
            ..Default::default()
        };
        ensure!(
            RegisterClassW(&wc) != 0,
            "Cannot register tray window class"
        );
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            UnregisterClassW(class.as_ptr(), instance);
            anyhow::bail!("Cannot create tray window");
        }
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: TRAY,
            hIcon: LoadIconW(instance, 1usize as _),
            ..Default::default()
        };
        let name = wide("Wallpapers");
        data.szTip[..name.len()].copy_from_slice(&name);
        let mut guard = TrayGuard {
            hwnd,
            instance,
            class,
            icon_added: false,
            timer: 0,
            data,
        };
        ensure!(
            Shell_NotifyIconW(NIM_ADD, &guard.data) != 0,
            "Cannot add tray icon"
        );
        guard.icon_added = true;
        guard.timer = SetTimer(hwnd, 1, 3000, None);
        ensure!(guard.timer != 0, "Cannot monitor tray preferences");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER && !Plan::load().is_some_and(|p| p.tray) {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
