use std::path::Path;
use windows_sys::Win32::{
    Foundation::*, Graphics::Dwm::*, System::Threading::*, UI::WindowsAndMessaging::*,
};

#[derive(Clone, Debug)]
pub struct OpenWindow {
    handle: usize,
    pid: u32,
    pub title: String,
    pub exe: String,
    pub name: String,
}
impl OpenWindow {
    pub fn focus(&self) -> bool {
        unsafe {
            let h = self.handle as HWND;
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if pid != self.pid || IsWindowVisible(h) == 0 {
                return false;
            }
            if IsIconic(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
            }
            SetForegroundWindow(h) != 0 || GetForegroundWindow() == h
        }
    }
    pub fn rank(&self, q: &str) -> Option<u8> {
        let name = self.name.to_lowercase();
        let title = self.title.to_lowercase();
        if name == q || title == q {
            Some(0)
        } else if name.starts_with(q) || title.starts_with(q) {
            Some(1)
        } else if name.contains(q) || title.contains(q) {
            Some(2)
        } else {
            None
        }
    }
}
pub fn list() -> Vec<OpenWindow> {
    let mut result: Vec<OpenWindow> = vec![];
    unsafe {
        EnumWindows(Some(collect), std::ptr::from_mut(&mut result) as LPARAM);
    }
    result
}
unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> i32 {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == GetCurrentProcessId() || IsWindowVisible(h) == 0 || h == GetShellWindow() {
            return 1;
        }
        let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
            || (style & WS_EX_APPWINDOW == 0 && !GetWindow(h, GW_OWNER).is_null())
        {
            return 1;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED as _,
            std::ptr::from_mut(&mut cloaked).cast(),
            4,
        );
        if cloaked != 0 {
            return 1;
        }
        let mut buf = [0u16; 1024];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&buf[..n as usize]);
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return 1;
        }
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(proc);
        if ok == 0 {
            return 1;
        }
        let exe = String::from_utf16_lossy(&buf[..len as usize]);
        let name = Path::new(&exe)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        (*(data as *mut Vec<OpenWindow>)).push(OpenWindow {
            handle: h as usize,
            pid,
            title,
            exe,
            name,
        });
        1
    }
}
#[cfg(test)]
pub fn discord() -> OpenWindow {
    OpenWindow {
        handle: 0,
        pid: 0,
        title: "#general".into(),
        exe: "Discord.exe".into(),
        name: "Discord".into(),
    }
}
