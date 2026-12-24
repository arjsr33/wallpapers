use super::*;
use std::{
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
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
    core::PCWSTR,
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
pub fn pick(_: &Path) -> Result<Option<PathBuf>> {
    let _com = Apartment::new()?;
    let title = wide("Choose wallpaper folder");
    let mut text = [0u16; 260];
    let info = BROWSEINFOW {
        lpszTitle: title.as_ptr(),
        pszDisplayName: text.as_mut_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX,
        ..Default::default()
    };
    unsafe {
        let ptr = SHBrowseForFolderW(&info);
        if ptr.is_null() {
            return Ok(None);
        }
        let ok = SHGetPathFromIDListW(ptr, text.as_mut_ptr());
        CoTaskMemFree(Some(ptr.cast()));
        ensure!(ok != 0, "Choose a local folder");
    }
    Ok(Some(
        String::from_utf16_lossy(&text[..text.iter().position(|&x| x == 0).unwrap_or(text.len())])
            .into(),
    ))
}
pub fn battery() -> bool {
    unsafe {
        let mut p = SYSTEM_POWER_STATUS::default();
        GetSystemPowerStatus(&mut p) != 0 && p.ACLineStatus == 0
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
pub fn set_desktop(paths: &[PathBuf]) -> Result<()> {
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
        for i in 0..api.GetMonitorDevicePathCount()? {
            let id = api.GetMonitorDevicePathAt(i)?;
            let path = wide(&paths[i as usize % paths.len()]);
            let res = api.SetWallpaper(PCWSTR(id.0), PCWSTR(path.as_ptr()));
            CoTaskMemFree(Some(id.0.cast()));
            res?;
        }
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
                    for (i, (label, _)) in TRAY_MENU.iter().enumerate() {
                        AppendMenuW(menu, MF_STRING, i + 1, wide(label).as_ptr());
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
        RegisterClassW(&wc);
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
        ensure!(!hwnd.is_null(), "Cannot create tray window");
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
