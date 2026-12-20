//! Appels Win32 bas niveau (FFI direct, sans dépendance lourde) et exécution
//! de commandes système.

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
struct ShQueryRbInfo {
    cb_size: u32,
    i64_size: i64,
    i64_num_items: i64,
}

#[repr(C)]
#[derive(Default)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Luid {
    low: u32,
    high: i32,
}

#[repr(C)]
struct TokenPrivileges {
    count: u32,
    luid: Luid,
    attributes: u32,
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(
        hwnd: isize,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
    fn SHQueryRecycleBinW(root: *const u16, info: *mut ShQueryRbInfo) -> i32;
    fn SHEmptyRecycleBinW(hwnd: isize, root: *const u16, flags: u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn SetConsoleOutputCP(cp: u32) -> i32;
    fn SetConsoleCP(cp: u32) -> i32;
    fn GetStdHandle(n: u32) -> isize;
    fn GetConsoleMode(h: isize, mode: *mut u32) -> i32;
    fn SetConsoleMode(h: isize, mode: u32) -> i32;
    fn GetTickCount64() -> u64;
    fn GetSystemPowerStatus(s: *mut SystemPowerStatus) -> i32;
    fn GetCurrentProcess() -> isize;
    fn CloseHandle(h: isize) -> i32;
    fn GetLongPathNameW(short: *const u16, long: *mut u16, len: u32) -> u32;
}

#[link(name = "user32")]
extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, win_ini: u32) -> i32;
}

#[repr(C)]
struct Margins {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const c_void, size: u32) -> i32;
    fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> isize;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: isize, access: u32, token: *mut isize) -> i32;
    fn LookupPrivilegeValueW(system: *const u16, name: *const u16, luid: *mut Luid) -> i32;
    fn AdjustTokenPrivileges(
        token: isize,
        disable_all: i32,
        new_state: *const TokenPrivileges,
        len: u32,
        prev: *mut c_void,
        ret_len: *mut u32,
    ) -> i32;
}

#[link(name = "ntdll")]
extern "system" {
    fn NtSetSystemInformation(class: i32, info: *mut c_void, len: u32) -> i32;
}

pub fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// Console en UTF-8 + couleurs ANSI.
pub fn init_console() {
    unsafe {
        SetConsoleOutputCP(65001);
        SetConsoleCP(65001);
        for std_id in [-11i32 as u32, -12i32 as u32] {
            let h = GetStdHandle(std_id);
            if h != 0 && h != -1 {
                let mut mode = 0u32;
                if GetConsoleMode(h, &mut mode) != 0 {
                    // ENABLE_VIRTUAL_TERMINAL_PROCESSING
                    SetConsoleMode(h, mode | 0x0004);
                }
            }
        }
    }
}

pub fn is_admin() -> bool {
    static ADMIN: OnceLock<bool> = OnceLock::new();
    *ADMIN.get_or_init(|| unsafe { IsUserAnAdmin() != 0 })
}

/// Relance OptiMole avec les droits administrateur (fenêtre UAC).
pub fn relaunch_as_admin(args: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let op = wide(OsStr::new("runas"));
    let file = wide(exe.as_os_str());
    let params = wide(OsStr::new(args));
    let r = unsafe {
        ShellExecuteW(0, op.as_ptr(), file.as_ptr(), params.as_ptr(), std::ptr::null(), 1)
    };
    r > 32
}

/// false si l'utilisateur a désactivé les « Effets d'animation » de Windows (mouvement réduit).
pub fn animations_enabled() -> bool {
    let mut on: i32 = 1;
    // SPI_GETCLIENTAREAANIMATION = 0x1042
    let ok = unsafe { SystemParametersInfoW(0x1042, 0, &mut on as *mut i32 as *mut c_void, 0) };
    ok == 0 || on != 0
}

/// Ouvre une adresse web dans le navigateur par défaut (https uniquement).
pub fn open_url(url: &str) -> bool {
    if !url.starts_with("https://") {
        return false;
    }
    let op = wide(OsStr::new("open"));
    let file = wide(OsStr::new(url));
    let r = unsafe { ShellExecuteW(0, op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
    r > 32
}

/// Barre de titre assortie au thème de l'app (mode sombre + couleurs, Windows 11).
/// Renvoie false si la fenêtre n'est pas encore trouvée.
pub fn style_titlebar(title: &str, dark: bool, caption: [u8; 3], text: [u8; 3]) -> bool {
    let t = wide(OsStr::new(title));
    let hwnd = unsafe { FindWindowW(std::ptr::null(), t.as_ptr()) };
    if hwnd == 0 {
        return false;
    }
    let on: i32 = dark as i32;
    let rgb = |c: [u8; 3]| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
    let (cap, txt) = (rgb(caption), rgb(text));
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, &on as *const i32 as *const c_void, 4); // DWMWA_USE_IMMERSIVE_DARK_MODE
        DwmSetWindowAttribute(hwnd, 35, &cap as *const u32 as *const c_void, 4); // DWMWA_CAPTION_COLOR
        DwmSetWindowAttribute(hwnd, 36, &txt as *const u32 as *const c_void, 4); // DWMWA_TEXT_COLOR
    }
    true
}

/// Matériau Mica de Windows 11 (22H2 et plus) derrière toute la fenêtre, barre de titre comprise.
/// Renvoie Some(true) s'il est actif, Some(false) s'il n'existe pas sur ce Windows, None si la fenêtre
/// n'est pas encore là.
pub fn enable_mica(title: &str, dark: bool) -> Option<bool> {
    let t = wide(OsStr::new(title));
    let hwnd = unsafe { FindWindowW(std::ptr::null(), t.as_ptr()) };
    if hwnd == 0 {
        return None;
    }
    let on: i32 = dark as i32;
    let mica: i32 = 2; // DWMSBT_MAINWINDOW
    let margins = Margins { left: -1, right: -1, top: -1, bottom: -1 };
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, &on as *const i32 as *const c_void, 4); // DWMWA_USE_IMMERSIVE_DARK_MODE
        let ok = DwmSetWindowAttribute(hwnd, 38, &mica as *const i32 as *const c_void, 4) == 0; // DWMWA_SYSTEMBACKDROP_TYPE
        if ok {
            DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
        Some(ok)
    }
}

pub fn uptime_secs() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

/// true si l'ordinateur possède une batterie (portable).
pub fn has_battery() -> bool {
    let mut s = SystemPowerStatus::default();
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
        return false;
    }
    // 128 = pas de batterie, 255 = inconnu
    s.battery_flag != 128 && s.battery_flag != 255
}

/// true si l'ordinateur est branché sur secteur.
pub fn on_ac_power() -> bool {
    let mut s = SystemPowerStatus::default();
    let ok = unsafe { GetSystemPowerStatus(&mut s) } != 0;
    ok && s.ac_line_status == 1
}

/// Taille (octets) et nombre d'éléments de la corbeille, tous lecteurs.
pub fn recycle_bin_info() -> Option<(u64, u64)> {
    let mut info = ShQueryRbInfo {
        cb_size: std::mem::size_of::<ShQueryRbInfo>() as u32,
        i64_size: 0,
        i64_num_items: 0,
    };
    let hr = unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) };
    if hr == 0 {
        Some((info.i64_size.max(0) as u64, info.i64_num_items.max(0) as u64))
    } else {
        None
    }
}

pub fn empty_recycle_bin() -> bool {
    // SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND
    let hr = unsafe { SHEmptyRecycleBinW(0, std::ptr::null(), 0x1 | 0x2 | 0x4) };
    hr == 0 || hr == 0x8000FFFFu32 as i32 // E_UNEXPECTED = déjà vide
}

fn enable_privilege(name: &str) -> bool {
    unsafe {
        let mut token: isize = 0;
        // TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY
        if OpenProcessToken(GetCurrentProcess(), 0x0020 | 0x0008, &mut token) == 0 {
            return false;
        }
        let mut luid = Luid::default();
        let wname = wide(OsStr::new(name));
        let ok = LookupPrivilegeValueW(std::ptr::null(), wname.as_ptr(), &mut luid) != 0
            && {
                let tp = TokenPrivileges { count: 1, luid, attributes: 0x2 /* SE_PRIVILEGE_ENABLED */ };
                AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut()) != 0
            };
        CloseHandle(token);
        ok
    }
}

/// Vide la "liste de mémoire en veille" (standby list) : c'est un cache que
/// Windows reconstruit tout seul. Utile contre les micro-saccades en jeu
/// quand la RAM est presque pleine. Aucune donnée n'est perdue.
pub fn purge_standby_list() -> Result<(), String> {
    if !is_admin() {
        return Err("droits administrateur requis".into());
    }
    if !enable_privilege("SeProfileSingleProcessPrivilege") {
        return Err("privilège SeProfileSingleProcessPrivilege refusé".into());
    }
    // SystemMemoryListInformation = 80, MemoryPurgeStandbyList = 4
    let mut cmd: i32 = 4;
    let status = unsafe {
        NtSetSystemInformation(80, &mut cmd as *mut i32 as *mut c_void, std::mem::size_of::<i32>() as u32)
    };
    if status == 0 {
        Ok(())
    } else {
        Err(format!("NTSTATUS 0x{:08X}", status as u32))
    }
}

/// Convertit un chemin court 8.3 (ex: LASRY~1) en chemin long.
pub fn long_path(p: &Path) -> PathBuf {
    let w = wide(p.as_os_str());
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetLongPathNameW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return p.to_path_buf();
    }
    buf.truncate(n);
    PathBuf::from(std::ffi::OsString::from_wide(&buf))
}

pub fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(|v| long_path(Path::new(&v)))
}

pub fn windir() -> PathBuf {
    env_path("WINDIR").unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

/// Volume à montrer à l'utilisateur (sur Windows : tous les lecteurs fixes).
pub fn is_user_volume(_mount: &Path) -> bool {
    true
}

pub fn system_drive() -> PathBuf {
    let d = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    PathBuf::from(format!("{}\\", d.trim_end_matches('\\')))
}

pub fn system32(exe: &str) -> PathBuf {
    windir().join("System32").join(exe)
}

/// Exécute une commande sans fenêtre et renvoie (succès, sortie texte).
pub fn run(exe: &Path, args: &[&str]) -> (bool, String) {
    match Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            let e = String::from_utf8_lossy(&o.stderr);
            if !e.trim().is_empty() {
                s.push('\n');
                s.push_str(&e);
            }
            (o.status.success(), s)
        }
        Err(e) => (false, e.to_string()),
    }
}

/// Exécute une commande en affichant sa sortie en direct (outils longs : sfc, DISM, defrag).
pub fn run_live(exe: &Path, args: &[&str]) -> Option<i32> {
    Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .status()
        .ok()
        .and_then(|s| s.code())
}

/// Exécute une commande sans fenêtre en lisant sa sortie au fil de l'eau
/// (chaque ligne, y compris les mises à jour « retour chariot » de progression).
/// Les octets nuls sont retirés : sfc écrit en UTF-16 quand sa sortie est redirigée.
pub fn run_streaming(exe: &Path, args: &[&str], on_line: &mut dyn FnMut(&str)) -> Option<i32> {
    use std::io::Read;
    let mut child = Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let mut buf = [0u8; 4096];
    let mut line: Vec<u8> = Vec::new();
    loop {
        match out.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                for &b in &buf[..n] {
                    match b {
                        0 => {}
                        13 | 10 => {
                            if !line.is_empty() {
                                on_line(&String::from_utf8_lossy(&line));
                                line.clear();
                            }
                        }
                        _ => line.push(b),
                    }
                }
            }
        }
    }
    if !line.is_empty() {
        on_line(&String::from_utf8_lossy(&line));
    }
    child.wait().ok()?.code()
}

/// Dernier pourcentage trouvé dans un texte (« [==== 45.2% ] », « 37 % effectuée »).
pub fn parse_percent(s: &str) -> Option<f32> {
    let b = s.as_bytes();
    let mut best = None;
    for (i, &c) in b.iter().enumerate() {
        if c != b'%' {
            continue;
        }
        let mut j = i;
        while j > 0 && b[j - 1] == b' ' {
            j -= 1;
        }
        let end = j;
        while j > 0 && (b[j - 1].is_ascii_digit() || b[j - 1] == b'.' || b[j - 1] == b',') {
            j -= 1;
        }
        if j < end {
            if let Ok(v) = s[j..end].replace(',', ".").parse::<f32>() {
                if (0.0..=100.0).contains(&v) {
                    best = Some(v / 100.0);
                }
            }
        }
    }
    best
}

/// Exécute un script Windows PowerShell 5.1 (sortie forcée en UTF-8).
pub fn powershell(script: &str) -> (bool, String) {
    let full = format!(
        "$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"
    );
    let ps = windir().join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    run(
        &ps,
        &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &full],
    )
}

/// Extrait le premier GUID (format 8-4-4-4-12) d'un texte.
pub fn find_guid(text: &str) -> Option<String> {
    let b = text.as_bytes();
    if b.len() < 36 {
        return None;
    }
    'outer: for i in 0..=b.len() - 36 {
        for (j, &c) in b[i..i + 36].iter().enumerate() {
            let dash = matches!(j, 8 | 13 | 18 | 23);
            if dash {
                if c != b'-' {
                    continue 'outer;
                }
            } else if !c.is_ascii_hexdigit() {
                continue 'outer;
            }
        }
        return Some(text[i..i + 36].to_ascii_lowercase());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_guid_in_powercfg_output() {
        let t = "GUID du mode de gestion de l'alimentation : 381b4222-f694-41f0-9685-ff5bb260df2e  (Utilisation normale)";
        assert_eq!(find_guid(t).as_deref(), Some("381b4222-f694-41f0-9685-ff5bb260df2e"));
        assert_eq!(find_guid("rien ici"), None);
    }

    #[test]
    fn parses_progress_percentages() {
        assert_eq!(parse_percent("[==========                 20.0%                ]"), Some(0.2));
        assert_eq!(parse_percent("Vérification 45 % effectuée."), Some(0.45));
        assert_eq!(parse_percent("aucun"), None);
    }
}
