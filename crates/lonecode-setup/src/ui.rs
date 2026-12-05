//! Finestre dell'installatore. Su Windows: finestre di sistema (TaskDialog con
//! pulsanti personalizzati come «SI» / «ANNULLA»; se non disponibile, MessageBox)
//! e scelta della cartella. Altrove (solo per prove): domande sul terminale.

use std::path::PathBuf;

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    pub fn w(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, utype: u32)
            -> i32;
        fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHBrowseForFolderW(lpbi: *mut BrowseInfoW) -> *mut c_void;
        fn SHGetPathFromIDListW(pidl: *const c_void, path: *mut u16) -> i32;
        fn ShellExecuteW(
            hwnd: *mut c_void,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> *mut c_void;
        fn SHChangeNotify(event: i32, flags: u32, item1: *const c_void, item2: *const c_void);
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
        fn CoTaskMemFree(p: *mut c_void);
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    #[repr(C)]
    struct BrowseInfoW {
        hwnd_owner: *mut c_void,
        pidl_root: *const c_void,
        display_name: *mut u16,
        title: *const u16,
        flags: u32,
        callback: Option<unsafe extern "system" fn(*mut c_void, u32, isize, isize) -> i32>,
        lparam: isize,
        image: i32,
    }

    #[repr(C, packed(1))]
    struct TaskDialogButton {
        id: i32,
        text: *const u16,
    }

    #[repr(C, packed(1))]
    struct TaskDialogConfig {
        cb_size: u32,
        hwnd_parent: *mut c_void,
        h_instance: *mut c_void,
        flags: i32,
        common_buttons: i32,
        window_title: *const u16,
        main_icon: *const u16,
        main_instruction: *const u16,
        content: *const u16,
        c_buttons: u32,
        buttons: *const TaskDialogButton,
        default_button: i32,
        c_radio: u32,
        radio: *const TaskDialogButton,
        default_radio: i32,
        verification_text: *const u16,
        expanded_info: *const u16,
        expanded_ctrl: *const u16,
        collapsed_ctrl: *const u16,
        footer_icon: *const u16,
        footer: *const u16,
        callback: *const c_void,
        callback_data: isize,
        cx_width: u32,
    }

    type TaskDialogIndirectFn =
        unsafe extern "system" fn(*const TaskDialogConfig, *mut i32, *mut i32, *mut i32) -> i32;

    const TDF_ALLOW_DIALOG_CANCELLATION: i32 = 0x0008;
    const TDF_USE_COMMAND_LINKS: i32 = 0x0010;
    const TD_INFORMATION_ICON: usize = 0xFFFD; // MAKEINTRESOURCE(-3)
    const TD_WARNING_ICON: usize = 0xFFFF;

    fn task_dialog_fn() -> Option<TaskDialogIndirectFn> {
        unsafe {
            let m = LoadLibraryW(w("comctl32.dll").as_ptr());
            if m.is_null() {
                return None;
            }
            let p = GetProcAddress(m, b"TaskDialogIndirect\0".as_ptr());
            if p.is_null() {
                None
            } else {
                Some(std::mem::transmute::<*mut c_void, TaskDialogIndirectFn>(p))
            }
        }
    }

    /// Finestra con pulsanti personalizzati. Ritorna l'indice del pulsante scelto,
    /// `None` se chiusa (X / Esc). `None` anche se il TaskDialog non è disponibile:
    /// allora chi chiama usa la MessageBox.
    pub fn task(
        title: &str,
        main: &str,
        content: &str,
        buttons: &[&str],
        links: bool,
        warn: bool,
    ) -> Result<Option<usize>, ()> {
        let f = task_dialog_fn().ok_or(())?;
        let (t, m, c) = (w(title), w(main), w(content));
        let texts: Vec<Vec<u16>> = buttons.iter().map(|b| w(b)).collect();
        let btns: Vec<TaskDialogButton> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| TaskDialogButton {
                id: 100 + i as i32,
                text: t.as_ptr(),
            })
            .collect();
        let mut cfg: TaskDialogConfig = unsafe { std::mem::zeroed() };
        cfg.cb_size = std::mem::size_of::<TaskDialogConfig>() as u32;
        cfg.flags = TDF_ALLOW_DIALOG_CANCELLATION | if links { TDF_USE_COMMAND_LINKS } else { 0 };
        cfg.window_title = t.as_ptr();
        cfg.main_icon = (if warn {
            TD_WARNING_ICON
        } else {
            TD_INFORMATION_ICON
        }) as *const u16;
        cfg.main_instruction = m.as_ptr();
        cfg.content = c.as_ptr();
        cfg.c_buttons = btns.len() as u32;
        cfg.buttons = btns.as_ptr();
        cfg.default_button = 100;
        let mut pressed = 0i32;
        let hr = unsafe {
            f(
                &cfg,
                &mut pressed,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if hr < 0 {
            return Err(());
        }
        let i = pressed - 100;
        Ok((i >= 0 && (i as usize) < buttons.len()).then_some(i as usize))
    }

    pub const MB_OK: u32 = 0x0;
    pub const MB_YESNO: u32 = 0x4;
    pub const MB_YESNOCANCEL: u32 = 0x3;
    pub const MB_ICONERROR: u32 = 0x10;
    pub const MB_ICONQUESTION: u32 = 0x20;
    pub const MB_ICONINFO: u32 = 0x40;
    pub const IDYES: i32 = 6;
    pub const IDNO: i32 = 7;

    pub fn message(title: &str, text: &str, flags: u32) -> i32 {
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                w(text).as_ptr(),
                w(title).as_ptr(),
                flags | 0x0001_0000, /* MB_SETFOREGROUND */
            )
        }
    }

    unsafe extern "system" fn browse_cb(
        hwnd: *mut c_void,
        msg: u32,
        _lp: isize,
        data: isize,
    ) -> i32 {
        const BFFM_INITIALIZED: u32 = 1;
        const BFFM_SETSELECTIONW: u32 = 0x400 + 103;
        if msg == BFFM_INITIALIZED && data != 0 {
            SendMessageW(hwnd, BFFM_SETSELECTIONW, 1, data);
        }
        0
    }

    pub fn pick_folder(title: &str, initial: &Path) -> Option<PathBuf> {
        const BIF_RETURNONLYFSDIRS: u32 = 0x1;
        const BIF_EDITBOX: u32 = 0x10;
        const BIF_NEWDIALOGSTYLE: u32 = 0x40;
        unsafe {
            CoInitializeEx(
                std::ptr::null_mut(),
                0x2, /* COINIT_APARTMENTTHREADED */
            );
        }
        let t = w(title);
        let init = w(&initial.to_string_lossy());
        let mut name = vec![0u16; 260];
        let mut bi = BrowseInfoW {
            hwnd_owner: std::ptr::null_mut(),
            pidl_root: std::ptr::null(),
            display_name: name.as_mut_ptr(),
            title: t.as_ptr(),
            flags: BIF_RETURNONLYFSDIRS | BIF_EDITBOX | BIF_NEWDIALOGSTYLE,
            callback: Some(browse_cb),
            lparam: init.as_ptr() as isize,
            image: 0,
        };
        let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
        if pidl.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 32768];
        let ok = unsafe { SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) };
        unsafe { CoTaskMemFree(pidl) };
        if ok == 0 {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }

    /// Riavvia questo programma come amministratore (finestra UAC di Windows).
    pub fn elevate(exe: &Path, params: &str) -> bool {
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                w("runas").as_ptr(),
                w(&exe.to_string_lossy()).as_ptr(),
                w(params).as_ptr(),
                std::ptr::null(),
                1,
            )
        };
        (r as usize) > 32
    }

    /// Avvisa Esplora file che le associazioni dei file sono cambiate.
    pub fn assoc_changed() {
        unsafe { SHChangeNotify(0x0800_0000, 0, std::ptr::null(), std::ptr::null()) };
    }
}

#[cfg(windows)]
pub use win::{assoc_changed, elevate};

/// Domanda con pulsanti scelti da noi (es. «SI» / «ANNULLA»). Ritorna l'indice
/// del pulsante; `None` se l'utente chiude la finestra.
pub fn ask(title: &str, main: &str, content: &str, buttons: &[&str], links: bool) -> Option<usize> {
    #[cfg(windows)]
    {
        match win::task(title, main, content, buttons, links, false) {
            Ok(r) => r,
            Err(()) => {
                // finestra classica: Sì/No (o Sì/No/Annulla) con la spiegazione dei pulsanti
                let legend: String = buttons
                    .iter()
                    .enumerate()
                    .map(|(i, b)| {
                        format!(
                            "\n  {} = {b}",
                            ["Sì", "No", "Annulla"].get(i).unwrap_or(&"?")
                        )
                    })
                    .collect();
                let flags = if buttons.len() >= 3 {
                    win::MB_YESNOCANCEL
                } else {
                    win::MB_YESNO
                };
                let r = win::message(
                    title,
                    &format!("{main}\n\n{content}\n{legend}"),
                    flags | win::MB_ICONQUESTION,
                );
                match r {
                    win::IDYES => Some(0),
                    win::IDNO if buttons.len() >= 2 => Some(1),
                    2 if buttons.len() >= 3 => Some(2),
                    _ => None,
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        println!("\n== {title} ==\n{main}\n{content}");
        for (i, b) in buttons.iter().enumerate() {
            println!("  [{}] {b}", i + 1);
        }
        let mut s = String::new();
        std::io::stdin().read_line(&mut s).ok()?;
        let _ = links;
        s.trim()
            .parse::<usize>()
            .ok()
            .filter(|n| *n >= 1 && *n <= buttons.len())
            .map(|n| n - 1)
    }
}

pub fn info(title: &str, text: &str) {
    #[cfg(windows)]
    {
        win::message(title, text, win::MB_OK | win::MB_ICONINFO);
    }
    #[cfg(not(windows))]
    println!("\n== {title} ==\n{text}");
}

pub fn error(title: &str, text: &str) {
    #[cfg(windows)]
    {
        win::message(title, text, win::MB_OK | win::MB_ICONERROR);
    }
    #[cfg(not(windows))]
    eprintln!("\n== {title} ==\n{text}");
}

pub fn pick_folder(title: &str, initial: &std::path::Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        win::pick_folder(title, initial)
    }
    #[cfg(not(windows))]
    {
        println!("{title} (Invio = {}):", initial.display());
        let mut s = String::new();
        std::io::stdin().read_line(&mut s).ok()?;
        let s = s.trim();
        Some(if s.is_empty() {
            initial.to_path_buf()
        } else {
            PathBuf::from(s)
        })
    }
}
