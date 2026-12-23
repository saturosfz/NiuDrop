// SPDX-License-Identifier: GPL-2.0-only
// Legacy nekodrop data/worker migration and cleanup portions adapted from NekoDrop, GPL-2.0-only; modified for NiuDrop.
use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
    KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Shell::{
    BROWSEINFOW, IShellLinkW, SHBrowseForFolderW, SHGetPathFromIDListW, SHGetSpecialFolderPathW,
    ShellLink, BIF_EDITBOX, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS,
};

use crate::payload;

pub const APP_NAME: &str = "NiuDrop";
pub const APP_VERSION: &str = env!("NIU_APP_VERSION");
pub const DEFAULT_DIR: &str = r"D:\Program Files\NiuDrop";
const UNINSTALL_EXE: &str = "Uninstall.exe";
const LEGACY_UNINSTALL_EXE: &str = "NiuDropUninstall.exe";
const UNINSTALL_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NiuDrop";
const LEGACY_INNO_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{A7C2E6B1-3F4D-4C8A-9E21-6D5B0F7A9C31}_is1";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FW_RULES: [(&str, &str); 4] = [
    ("NiuDrop Xiaomi receiver", "XiaoMiShare.exe"),
    ("NiuDrop Huawei share", "HuaweiShare.exe"),
    ("NiuDrop OPPO share", "OPPOshare.exe"),
    ("NiuDrop App", "NiuDrop.exe"),
];
const OLD_WORKERS: [&str; 2] = ["nekodrop-huaweishare.exe", "nekodrop-xiaomi.exe"];
const KILL_TARGETS: [&str; 6] = [
    "NiuDrop.exe",
    "HuaweiShare.exe",
    "OPPOshare.exe",
    "XiaoMiShare.exe",
    "nekodrop-huaweishare.exe",
    "nekodrop-xiaomi.exe",
];

pub struct Progress {
    pct: Arc<AtomicU32>,
    stage: Arc<Mutex<String>>,
}

impl Progress {
    pub fn from_parts(pct: Arc<AtomicU32>, stage: Arc<Mutex<String>>) -> Self {
        Self { pct, stage }
    }

    pub fn set(&self, pct: u32, stage: impl Into<String>) {
        self.pct.store(pct.min(100), Ordering::Relaxed);
        if let Ok(mut g) = self.stage.lock() {
            *g = stage.into();
        }
    }
}

// ---------- small helpers ----------

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn hidden(cmd: &mut Command) {
    cmd.creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
}

fn run_tool(exe: &str, args: &[String]) {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    hidden(&mut cmd);
    let _ = cmd.status();
}

fn kill_processes() {
    for name in KILL_TARGETS {
        run_tool("taskkill.exe", &["/F".into(), "/IM".into(), name.into()]);
    }
}

pub fn default_install_dir() -> PathBuf {
    if let Some(dir) = read_install_location() {
        return dir;
    }
    PathBuf::from(DEFAULT_DIR)
}

fn read_install_location() -> Option<PathBuf> {
    unsafe {
        for subkey in [UNINSTALL_SUBKEY, LEGACY_INNO_SUBKEY] {
            let mut hkey = HKEY::default();
            let sub = wide(subkey);
            let err = RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(sub.as_ptr()),
                None,
                KEY_READ,
                &mut hkey,
            );
            if err != ERROR_SUCCESS {
                continue;
            }
            let name = if subkey == UNINSTALL_SUBKEY {
                "InstallLocation"
            } else {
                "Inno Setup: App Path"
            };
            let value = reg_query_sz(hkey, name);
            let _ = RegCloseKey(hkey);
            if let Some(v) = value {
                if !v.is_empty() {
                    return Some(PathBuf::from(v));
                }
            }
        }
    }
    None
}

unsafe fn reg_query_sz(hkey: HKEY, value_name: &str) -> Option<String> {
    let name = wide(value_name);
    let mut ty = REG_VALUE_TYPE::default();
    let mut size: u32 = 0;
    let err = RegQueryValueExW(
        hkey,
        PCWSTR(name.as_ptr()),
        None,
        Some(&mut ty),
        None,
        Some(&mut size),
    );
    if err != ERROR_SUCCESS || size == 0 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2) + 1];
    let mut size2 = (buf.len() * 2) as u32;
    let err = RegQueryValueExW(
        hkey,
        PCWSTR(name.as_ptr()),
        None,
        Some(&mut ty),
        Some(buf.as_mut_ptr() as *mut u8),
        Some(&mut size2),
    );
    if err != ERROR_SUCCESS {
        return None;
    }
    let len = (size2 as usize / 2).min(buf.len());
    let mut end = len;
    while end > 0 && buf[end - 1] == 0 {
        end -= 1;
    }
    Some(String::from_utf16_lossy(&buf[..end]))
}

unsafe fn reg_set_sz(hkey: HKEY, name: &str, value: &str) -> Result<(), String> {
    let name_w = wide(name);
    let val_w = wide(value);
    let bytes = std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2);
    let err = RegSetValueExW(
        hkey,
        PCWSTR(name_w.as_ptr()),
        None,
        REG_SZ,
        Some(bytes),
    );
    if err != ERROR_SUCCESS {
        return Err(format!("写入注册表值 {name} 失败: {}", err.0));
    }
    Ok(())
}

unsafe fn reg_set_dword(hkey: HKEY, name: &str, value: u32) -> Result<(), String> {
    let name_w = wide(name);
    let bytes = value.to_le_bytes();
    let err = RegSetValueExW(
        hkey,
        PCWSTR(name_w.as_ptr()),
        None,
        REG_DWORD,
        Some(&bytes),
    );
    if err != ERROR_SUCCESS {
        return Err(format!("写入注册表值 {name} 失败: {}", err.0));
    }
    Ok(())
}

fn write_uninstall_registry(dir: &Path) -> Result<(), String> {
    unsafe {
        let sub = wide(UNINSTALL_SUBKEY);
        let mut hkey = HKEY::default();
        let err = RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(sub.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if err != ERROR_SUCCESS {
            return Err(format!("无法创建卸载注册表项: {}", err.0));
        }
        let res = (|| -> Result<(), String> {
            let dir_s = dir.display().to_string();
            let exe = dir.join("NiuDrop.exe");
            let unins = dir.join(UNINSTALL_EXE);
            reg_set_sz(hkey, "DisplayName", APP_NAME)?;
            reg_set_sz(hkey, "DisplayVersion", APP_VERSION)?;
            reg_set_sz(hkey, "Publisher", APP_NAME)?;
            reg_set_sz(hkey, "DisplayIcon", &format!("{},0", exe.display()))?;
            reg_set_sz(hkey, "InstallLocation", &dir_s)?;
            reg_set_sz(
                hkey,
                "UninstallString",
                &format!("\"{}\" --uninstall", unins.display()),
            )?;
            reg_set_sz(
                hkey,
                "QuietUninstallString",
                &format!("\"{}\" --uninstall --silent", unins.display()),
            )?;
            reg_set_dword(hkey, "NoModify", 1)?;
            reg_set_dword(hkey, "NoRepair", 1)?;
            Ok(())
        })();
        let _ = RegCloseKey(hkey);
        res
    }
}

fn delete_registry_keys() {
    unsafe {
        for subkey in [UNINSTALL_SUBKEY, LEGACY_INNO_SUBKEY] {
            let sub = wide(subkey);
            let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, PCWSTR(sub.as_ptr()));
        }
        let run = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let name = wide(APP_NAME);
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(run.as_ptr()), PCWSTR(name.as_ptr()));
    }
}

// ---------- shortcuts ----------

struct ComGuard(bool);

impl ComGuard {
    fn new() -> Result<Self, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if hr.is_ok() {
                Ok(ComGuard(true))
            } else if hr.0 == 0x8001_0106u32 as i32 {
                // RPC_E_CHANGED_MODE: already initialized differently, don't uninit.
                Ok(ComGuard(false))
            } else {
                Err(format!("COM 初始化失败: 0x{:08X}", hr.0 as u32))
            }
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn create_shortcut(
    lnk_path: &Path,
    target: &Path,
    args: &str,
    description: &str,
    icon: &Path,
    workdir: &Path,
) -> Result<(), String> {
    let _com = ComGuard::new()?;
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let target_w = wide(&target.display().to_string());
        link.SetPath(PCWSTR(target_w.as_ptr())).map_err(|e| e.to_string())?;
        let args_w = wide(args);
        link.SetArguments(PCWSTR(args_w.as_ptr())).map_err(|e| e.to_string())?;
        let desc_w = wide(description);
        link.SetDescription(PCWSTR(desc_w.as_ptr())).map_err(|e| e.to_string())?;
        let work_w = wide(&workdir.display().to_string());
        link.SetWorkingDirectory(PCWSTR(work_w.as_ptr()))
            .map_err(|e| e.to_string())?;
        let icon_w = wide(&icon.display().to_string());
        link.SetIconLocation(PCWSTR(icon_w.as_ptr()), 0)
            .map_err(|e| e.to_string())?;
        let persist: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        if let Some(parent) = lnk_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建快捷方式目录失败: {e}"))?;
        }
        let lnk_w = wide(&lnk_path.display().to_string());
        persist
            .Save(PCWSTR(lnk_w.as_ptr()), true)
            .map_err(|e| format!("写入快捷方式失败: {e}"))?;
    }
    Ok(())
}

fn start_menu_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join(r"Microsoft\Windows\Start Menu\Programs\NiuDrop")
}

fn desktop_dir() -> PathBuf {
    unsafe {
        let mut buf = [0u16; 260];
        let ok = SHGetSpecialFolderPathW(None, &mut buf, 0x0010, false);
        if ok.as_bool() {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            return PathBuf::from(String::from_utf16_lossy(&buf[..len]));
        }
    }
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Administrator"))
        .join("Desktop")
}

fn create_shortcuts(dir: &Path, desktop: bool) -> Result<(), String> {
    let exe = dir.join("NiuDrop.exe");
    let unins = dir.join(UNINSTALL_EXE);
    let menu = start_menu_dir();
    fs::create_dir_all(&menu).map_err(|e| format!("创建开始菜单目录失败: {e}"))?;
    create_shortcut(
        &menu.join("NiuDrop.lnk"),
        &exe,
        "",
        "NiuDrop",
        &exe,
        dir,
    )?;
    create_shortcut(
        &menu.join("卸载 NiuDrop.lnk"),
        &unins,
        "--uninstall",
        "卸载 NiuDrop",
        &exe,
        dir,
    )?;
    if desktop {
        let desktop = desktop_dir();
        let _ = fs::create_dir_all(&desktop);
        create_shortcut(
            &desktop.join("NiuDrop.lnk"),
            &exe,
            "",
            "NiuDrop",
            &exe,
            dir,
        )?;
    }
    Ok(())
}

fn delete_shortcuts() {
    let menu = start_menu_dir();
    let _ = fs::remove_file(menu.join("NiuDrop.lnk"));
    let _ = fs::remove_file(menu.join("卸载 NiuDrop.lnk"));
    let _ = fs::remove_dir(&menu);
    let _ = fs::remove_file(desktop_dir().join("NiuDrop.lnk"));
}

// ---------- firewall ----------

fn set_firewall(dir: &Path, add: bool) {
    for (name, file) in FW_RULES {
        // Do not embed quotes here: std::process::Command already quotes arguments with spaces.
        let rule = format!("name={name}");
        if add {
            let exe = dir.join(file);
            let prog = format!("program={}", exe.display());
            run_tool(
                "netsh.exe",
                &[
                    "advfirewall".into(),
                    "firewall".into(),
                    "delete".into(),
                    "rule".into(),
                    rule.clone(),
                ],
            );
            run_tool(
                "netsh.exe",
                &[
                    "advfirewall".into(),
                    "firewall".into(),
                    "add".into(),
                    "rule".into(),
                    rule,
                    "dir=in".into(),
                    "action=allow".into(),
                    prog,
                    "enable=yes".into(),
                    "profile=any".into(),
                ],
            );
        } else {
            run_tool(
                "netsh.exe",
                &[
                    "advfirewall".into(),
                    "firewall".into(),
                    "delete".into(),
                    "rule".into(),
                    rule,
                ],
            );
        }
    }
}

// ---------- install ----------

pub fn install(
    dir: &Path,
    desktop_shortcut: bool,
    progress: Progress,
) -> Result<(), String> {
    progress.set(2, "准备安装目录…");
    if dir.as_os_str().is_empty() || dir.parent().is_none() {
        return Err("安装目录无效".into());
    }
    fs::create_dir_all(dir).map_err(|e| format!("无法创建安装目录 {}: {e}", dir.display()))?;

    progress.set(8, "正在结束正在运行的 NiuDrop…");
    kill_processes();

    progress.set(14, "清理旧版本残留文件…");
    for old in OLD_WORKERS {
        let _ = fs::remove_file(dir.join(old));
    }
    let _ = fs::remove_file(dir.join("unins000.exe"));
    let _ = fs::remove_file(dir.join("unins000.dat"));
    let _ = fs::remove_file(dir.join(LEGACY_UNINSTALL_EXE));

    let entries = payload::entries()?;
    let has_uninstaller = entries.iter().any(|e| e.name == UNINSTALL_EXE);
    let total = entries.len().max(1) as u32;
    for (i, entry) in entries.iter().enumerate() {
        let stage = format!("正在释放 {}…", entry.name);
        progress.set(18 + (i as u32 * 42) / total, stage);
        let dst = dir.join(&entry.name);
        let tmp = dir.join(format!(".{}.tmp", entry.name));
        fs::write(&tmp, &entry.data)
            .map_err(|e| format!("写入 {} 失败: {e}", tmp.display()))?;
        if dst.exists() {
            let _ = fs::remove_file(&dst);
        }
        fs::rename(&tmp, &dst)
            .map_err(|e| format!("替换 {} 失败: {e}", dst.display()))?;
    }

    progress.set(64, "正在写入卸载程序…");
    if !has_uninstaller {
        let self_exe = std::env::current_exe().map_err(|e| format!("获取当前程序路径失败: {e}"))?;
        let unins_dst = dir.join(UNINSTALL_EXE);
        let unins_tmp = dir.join(format!(".{UNINSTALL_EXE}.tmp"));
        fs::copy(&self_exe, &unins_tmp).map_err(|e| format!("写入卸载程序失败: {e}"))?;
        if unins_dst.exists() {
            let _ = fs::remove_file(&unins_dst);
        }
        fs::rename(&unins_tmp, &unins_dst).map_err(|e| format!("替换卸载程序失败: {e}"))?;
    }

    progress.set(74, "正在创建快捷方式…");
    create_shortcuts(dir, desktop_shortcut)?;

    progress.set(84, "正在写入卸载信息…");
    write_uninstall_registry(dir)?;
    // Remove stale Inno Setup uninstall entry (same registry key is overwritten above,
    // legacy key is removed inside delete_registry_keys only on uninstall).
    unsafe {
        let sub = wide(LEGACY_INNO_SUBKEY);
        let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, PCWSTR(sub.as_ptr()));
    }

    progress.set(92, "正在配置防火墙规则…");
    set_firewall(dir, true);

    progress.set(100, "安装完成");
    Ok(())
}

// ---------- uninstall ----------

fn is_safe_install_dir(dir: &Path) -> bool {
    let s = dir.display().to_string();
    if s.len() < 6 {
        return false;
    }
    let p = dir.to_string_lossy().to_lowercase();
    if p == r"c:\windows" || p == r"c:\program files" || p == r"c:\" || p.ends_with(":\\") {
        return false;
    }
    dir.join("NiuDrop.exe").is_file() || dir.join(UNINSTALL_EXE).is_file()
}

pub fn wait_for_pid(pid: u32) {
    if pid == 0 {
        return;
    }
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(h, 15_000);
        }
    }
}

pub fn uninstall(dir: &Path, progress: Progress) -> Result<(), String> {
    progress.set(5, "正在结束 NiuDrop 相关进程…");
    // The temporary uninstaller must not kill itself: it runs from %TEMP%.
    kill_processes();
    thread::sleep(Duration::from_millis(300));

    progress.set(20, "正在删除快捷方式…");
    delete_shortcuts();

    progress.set(35, "正在移除防火墙规则…");
    set_firewall(dir, false);

    progress.set(50, "正在清理注册表…");
    delete_registry_keys();

    progress.set(65, "正在删除程序文件…");
    if is_safe_install_dir(dir) {
        let mut last_err = None;
        for _ in 0..12 {
            match fs::remove_dir_all(dir) {
                Ok(()) => {
                    last_err = None;
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    thread::sleep(Duration::from_millis(350));
                }
            }
        }
        if let Some(e) = last_err {
            return Err(format!("删除安装目录失败 {}: {e}", dir.display()));
        }
    } else {
        // Fallback: remove known files only, never an arbitrary directory.
        for name in [
            "NiuDrop.exe",
            "HuaweiShare.exe",
            "OPPOshare.exe",
            "XiaoMiShare.exe",
            "LICENSE",
            "LICENSE-GPL-3.0.txt",
            "LICENSE-APACHE-2.0.txt",
            "LICENSE.hyperclix.txt",
            "THIRD-PARTY-NOTICES.txt",
            "SOURCE.txt",
            "README.md",
            UNINSTALL_EXE,
            LEGACY_UNINSTALL_EXE,
        ] {
            let _ = fs::remove_file(dir.join(name));
        }
        let _ = fs::remove_dir(dir.join("data"));
        let _ = fs::remove_dir(dir);
    }

    progress.set(100, "卸载完成");
    Ok(())
}

pub fn spawn_cleanup_copy(dir: &Path, silent: bool) -> Result<(), String> {
    let self_exe = std::env::current_exe().map_err(|e| format!("获取当前程序路径失败: {e}"))?;
    let temp = std::env::temp_dir();
    let pid = std::process::id();
    let copy = temp.join(format!("Uninstall-{pid}.exe"));
    fs::copy(&self_exe, &copy).map_err(|e| format!("创建临时卸载程序失败: {e}"))?;
    let mut cmd = Command::new(&copy);
    cmd.arg("--uninstall")
        .arg("--cleanup")
        .arg("--dir")
        .arg(dir)
        .arg("--wait-pid")
        .arg(pid.to_string());
    if silent {
        cmd.arg("--silent");
    }
    hidden(&mut cmd);
    cmd.spawn().map_err(|e| format!("启动卸载程序失败: {e}"))?;
    Ok(())
}

pub fn schedule_self_delete() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let s = exe.display().to_string();
    let target = std::env::temp_dir()
        .join("niudrop-uninstall-cleanup.cmd");
    let script = format!(
        "@echo off\r\nping -n 2 127.0.0.1 >nul\r\ndel /f /q \"{s}\" >nul 2>nul\r\ndel /f /q \"%~f0\" >nul 2>nul\r\n"
    );
    if fs::write(&target, script).is_ok() {
        let mut cmd = Command::new("cmd.exe");
        cmd.arg("/C").arg(&target);
        hidden(&mut cmd);
        let _ = cmd.spawn();
    }
}

// ---------- dialogs helpers ----------

pub fn browse_folder(initial: &Path) -> Option<PathBuf> {
    let _com = ComGuard::new().ok()?;
    unsafe {
        let title = wide("选择 NiuDrop 安装目录");
        let buf = [0u16; 260];
        let mut display = buf;
        let bi = BROWSEINFOW {
            hwndOwner: HWND::default(),
            pidlRoot: std::ptr::null_mut(),
            pszDisplayName: windows::core::PWSTR(display.as_mut_ptr()),
            lpszTitle: PCWSTR(title.as_ptr()),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX,
            lpfn: None,
            lParam: windows::Win32::Foundation::LPARAM(0),
            iImage: 0,
        };
        let _ = initial;
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut path_buf = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl as *const _, &mut path_buf).as_bool();
        CoTaskMemFree(Some(pidl as *const std::ffi::c_void));
        if !ok {
            return None;
        }
        let len = path_buf.iter().position(|&c| c == 0).unwrap_or(0);
        if len == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&path_buf[..len])))
    }
}