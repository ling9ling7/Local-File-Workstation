//! Windows 资源管理器右键快速转换集成：用户级（HKCU）注册表静态 Verb。
//! 只读写本应用持有的 `FileWorkstation.QuickConvert` 键，不触碰其它应用的数据；
//! 非 Windows 平台安全降级（available=false，启用返回错误）。

use serde::Serialize;
use std::path::Path;

use crate::quick_args::quote_arg;

/// 注册右键菜单的扩展名清单（来自引擎实际能力；txt 无对应转换分支，不注册）。
pub const SHELL_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "mp3", "wav", "flac", "aac", "ogg",
    "opus", "m4a", "mp4", "mkv", "mov", "webm", "avi", "md", "html", "htm", "docx", "epub", "pdf",
    "zip", "tar", "tgz", "gz", "json", "xml", "csv", "tsv", "yaml", "yml",
];

/// verb 子键名（shell 下），只删此键、不动同级其它 verb。
const VERB_NAME: &str = "FileWorkstation.QuickConvert";
/// 右键菜单标签（verb 默认值）。
#[cfg(target_os = "windows")]
const VERB_LABEL: &str = "使用 FileWorkstation 快速转换...";

/// 某扩展名的 verb 键路径（HKCU 下的相对路径）。
pub fn verb_key_path(ext: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\{VERB_NAME}")
}

/// verb 的 command 值：`{引用后的 exe} --quick-convert --source "%1"`。
pub fn verb_command(exe: &Path) -> String {
    format!(
        "{} --quick-convert --source \"%1\"",
        quote_arg(&exe.to_string_lossy())
    )
}

/// verb 的 Icon 值：`"<exe>,0"`（整体引用，exe 内含逗号时不被当作图标索引分隔符；
/// 内部转义沿用 `quote_arg` 规则）。
pub fn verb_icon_value(exe: &Path) -> String {
    let raw = exe.to_string_lossy();
    let quoted = quote_arg(&raw);
    if quoted.len() >= 2 && quoted.starts_with('"') && quoted.ends_with('"') {
        // quote_arg 已引用：去掉外层引号后把 ,0 放进引号内，内部转义保持不变。
        format!("{},0\"", &quoted[..quoted.len() - 1])
    } else {
        format!("\"{raw},0\"")
    }
}

/// 右键集成状态（注册表实读结果）。
#[derive(Debug, Clone, Serialize)]
pub struct ShellStatus {
    pub available: bool,
    pub registered: bool,
    pub exe_path: Option<String>,
    pub path_valid: bool,
    pub extensions: Vec<String>,
}

#[cfg(not(target_os = "windows"))]
pub fn shell_status() -> ShellStatus {
    ShellStatus {
        available: false,
        registered: false,
        exe_path: None,
        path_valid: false,
        extensions: Vec::new(),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn shell_enable() -> Result<ShellStatus, String> {
    Err("右键快速转换集成仅在 Windows 桌面版可用".into())
}

#[cfg(not(target_os = "windows"))]
pub fn shell_disable() -> Result<(), String> {
    Err("右键快速转换集成仅在 Windows 桌面版可用".into())
}

#[cfg(target_os = "windows")]
pub fn shell_status() -> ShellStatus {
    let extensions: Vec<String> = SHELL_EXTENSIONS
        .iter()
        .filter(|ext| verb_key_exists(ext))
        .map(|ext| ext.to_string())
        .collect();
    let first_ext = SHELL_EXTENSIONS[0];
    // 首个扩展名的 verb 键存在即视为已注册；exe_path 为其 command 解析出的路径。
    let registered = verb_key_exists(first_ext);
    let exe_path = if registered {
        read_exe_path(first_ext)
    } else {
        None
    };
    let path_valid = exe_path
        .as_deref()
        .is_some_and(registered_path_is_current);
    ShellStatus {
        available: true,
        registered,
        exe_path,
        path_valid,
        extensions,
    }
}

#[cfg(target_os = "windows")]
pub fn shell_enable() -> Result<ShellStatus, String> {
    let exe =
        std::env::current_exe().map_err(|e| format!("无法取得当前程序路径，无法注册右键菜单：{e}"))?;
    let exe_str = exe.to_string_lossy().into_owned();
    let command = verb_command(&exe);
    for ext in SHELL_EXTENSIONS {
        unsafe { enable_one(ext, &exe_str, &command) }?;
    }
    Ok(shell_status())
}

#[cfg(target_os = "windows")]
pub fn shell_disable() -> Result<(), String> {
    // 逐扩展名仅删本应用 verb 子键；不存在跳过，其余失败记录首个错误但继续清理。
    let mut first_err: Option<String> = None;
    for ext in SHELL_EXTENSIONS {
        if let Err(e) = delete_verb(ext) && first_err.is_none() {
            first_err = Some(e);
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// 从 command 字符串解析首个参数（exe 路径），按 Windows 命令行引用规则去引号。
#[cfg(target_os = "windows")]
fn parse_command_exe(command: &str) -> Option<String> {
    let mut out = String::new();
    let mut in_quotes = false;
    let mut backslashes = 0usize;
    let mut started = false;
    for c in command.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..backslashes / 2 {
                    out.push('\\');
                }
                if backslashes % 2 == 1 {
                    out.push('"');
                } else {
                    in_quotes = !in_quotes;
                }
                backslashes = 0;
                started = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if started {
                    break;
                }
            }
            _ => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(c);
                started = true;
            }
        }
    }
    for _ in 0..backslashes {
        out.push('\\');
    }
    if started && !out.is_empty() {
        Some(out)
    } else {
        None
    }
}

/// 注册路径是否指向当前 exe：文件存在且 canonicalize 结果与 current_exe 相同。
#[cfg(target_os = "windows")]
fn registered_path_is_current(candidate: &str) -> bool {
    let path = Path::new(candidate);
    if !path.is_file() {
        return false;
    }
    let Ok(canonical) = path.canonicalize() else {
        return false;
    };
    let Ok(current) = std::env::current_exe() else {
        return false;
    };
    let Ok(current_canonical) = current.canonicalize() else {
        return false;
    };
    canonical == current_canonical
}

#[cfg(target_os = "windows")]
const HKCU: isize = -2147483647; // 0x80000001 的有符号等价
#[cfg(target_os = "windows")]
const REG_SZ: u32 = 1;
#[cfg(target_os = "windows")]
const KEY_SET_VALUE: u32 = 0x0002;
#[cfg(target_os = "windows")]
const KEY_CREATE_SUB_KEY: u32 = 0x0004;
#[cfg(target_os = "windows")]
const KEY_READ: u32 = 0x20019;

#[cfg(target_os = "windows")]
fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
unsafe fn winapi_reg_open_key(
    hkey: *mut std::ffi::c_void,
    subkey: &str,
    sam: u32,
    out: &mut *mut std::ffi::c_void,
) -> i32 {
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: *mut std::ffi::c_void,
            subkey: *const u16,
            options: u32,
            sam: u32,
            result: *mut *mut std::ffi::c_void,
        ) -> i32;
    }
    let wide = wide_null(subkey);
    unsafe { RegOpenKeyExW(hkey, wide.as_ptr(), 0, sam, out) }
}

#[cfg(target_os = "windows")]
unsafe fn winapi_reg_create_key(
    hkey: *mut std::ffi::c_void,
    subkey: &str,
    sam: u32,
    out: &mut *mut std::ffi::c_void,
) -> i32 {
    unsafe extern "system" {
        fn RegCreateKeyExW(
            hkey: *mut std::ffi::c_void,
            subkey: *const u16,
            reserved: u32,
            class: *const u16,
            options: u32,
            sam: u32,
            security: *const std::ffi::c_void,
            result: *mut *mut std::ffi::c_void,
            disposition: *mut u32,
        ) -> i32;
    }
    let wide = wide_null(subkey);
    unsafe {
        RegCreateKeyExW(
            hkey,
            wide.as_ptr(),
            0,
            std::ptr::null(),
            0,
            sam,
            std::ptr::null(),
            out,
            std::ptr::null_mut(),
        )
    }
}

#[cfg(target_os = "windows")]
unsafe fn winapi_reg_set_string(
    hkey: *mut std::ffi::c_void,
    name: &str,
    value: &str,
) -> i32 {
    unsafe extern "system" {
        fn RegSetValueExW(
            hkey: *mut std::ffi::c_void,
            name: *const u16,
            reserved: u32,
            r#type: u32,
            data: *const u8,
            cb_data: u32,
        ) -> i32;
    }
    let wide = wide_null(name);
    let value_wide = wide_null(value);
    let bytes: Vec<u8> = value_wide.iter().flat_map(|w| w.to_le_bytes()).collect();
    unsafe {
        RegSetValueExW(
            hkey,
            wide.as_ptr(),
            0,
            REG_SZ,
            bytes.as_ptr(),
            bytes.len() as u32,
        )
    }
}

#[cfg(target_os = "windows")]
unsafe fn winapi_reg_query_string(hkey: *mut std::ffi::c_void, name: &str) -> Option<String> {
    unsafe extern "system" {
        fn RegQueryValueExW(
            hkey: *mut std::ffi::c_void,
            name: *const u16,
            reserved: *mut u32,
            r#type: *mut u32,
            data: *mut u8,
            cb_data: *mut u32,
        ) -> i32;
    }
    let wide = wide_null(name);
    let mut size: u32 = 0;
    let ret = unsafe {
        RegQueryValueExW(
            hkey,
            wide.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if ret != 0 || size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let mut value_type: u32 = 0;
    let ret = unsafe {
        RegQueryValueExW(
            hkey,
            wide.as_ptr(),
            std::ptr::null_mut(),
            &mut value_type,
            buf.as_mut_ptr(),
            &mut size,
        )
    };
    if ret != 0 || value_type != REG_SZ {
        return None;
    }
    buf.truncate(size as usize);
    let units: Vec<u16> = buf
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let text = String::from_utf16_lossy(&units);
    let trimmed = text.trim_end_matches('\0');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(target_os = "windows")]
unsafe fn winapi_reg_delete_tree(hkey: *mut std::ffi::c_void, subkey: &str) -> i32 {
    unsafe extern "system" {
        fn RegDeleteTreeW(hkey: *mut std::ffi::c_void, subkey: *const u16) -> i32;
    }
    let wide = wide_null(subkey);
    unsafe { RegDeleteTreeW(hkey, wide.as_ptr()) }
}

#[cfg(target_os = "windows")]
unsafe fn winapi_reg_close(hkey: *mut std::ffi::c_void) {
    unsafe extern "system" {
        fn RegCloseKey(hkey: *mut std::ffi::c_void) -> i32;
    }
    unsafe {
        let _ = RegCloseKey(hkey);
    }
}

#[cfg(target_os = "windows")]
fn verb_key_exists(ext: &str) -> bool {
    unsafe {
        let mut hkey = std::ptr::null_mut();
        let ret = winapi_reg_open_key(
            HKCU as *mut _,
            &verb_key_path(ext),
            KEY_READ,
            &mut hkey,
        );
        if ret == 0 && !hkey.is_null() {
            winapi_reg_close(hkey);
            true
        } else {
            false
        }
    }
}

#[cfg(target_os = "windows")]
fn read_exe_path(ext: &str) -> Option<String> {
    unsafe {
        let mut verb_key = std::ptr::null_mut();
        let ret = winapi_reg_open_key(
            HKCU as *mut _,
            &verb_key_path(ext),
            KEY_READ,
            &mut verb_key,
        );
        if ret != 0 || verb_key.is_null() {
            return None;
        }
        let mut command_key = std::ptr::null_mut();
        let ret = winapi_reg_open_key(verb_key, "command", KEY_READ, &mut command_key);
        let command = if ret == 0 && !command_key.is_null() {
            let value = winapi_reg_query_string(command_key, "");
            winapi_reg_close(command_key);
            value
        } else {
            None
        };
        winapi_reg_close(verb_key);
        command.as_deref().and_then(parse_command_exe)
    }
}

#[cfg(target_os = "windows")]
unsafe fn enable_one(ext: &str, exe_str: &str, command: &str) -> Result<(), String> {
    let err = |ret: i32| format!("注册 .{ext} 右键菜单失败（错误码 {ret}）");
    unsafe {
        let mut verb_key = std::ptr::null_mut();
        let ret = winapi_reg_create_key(
            HKCU as *mut _,
            &verb_key_path(ext),
            KEY_SET_VALUE | KEY_CREATE_SUB_KEY,
            &mut verb_key,
        );
        if ret != 0 {
            return Err(err(ret));
        }
        let result = (|| -> Result<(), String> {
            let ret = winapi_reg_set_string(verb_key, "", VERB_LABEL);
            if ret != 0 {
                return Err(err(ret));
            }
            let mut command_key = std::ptr::null_mut();
            let ret =
                winapi_reg_create_key(verb_key, "command", KEY_SET_VALUE, &mut command_key);
            if ret != 0 {
                return Err(err(ret));
            }
            let ret = winapi_reg_set_string(command_key, "", command);
            winapi_reg_close(command_key);
            if ret != 0 {
                return Err(err(ret));
            }
            // Icon 仅菜单图标：command 已写入后尽力写入，失败只记录不中断（不影响菜单功能）。
            let icon_value = verb_icon_value(Path::new(exe_str));
            let ret = winapi_reg_set_string(verb_key, "Icon", &icon_value);
            if ret != 0 {
                eprintln!("写入 .{ext} 右键菜单 Icon 失败（错误码 {ret}），已忽略");
            }
            Ok(())
        })();
        winapi_reg_close(verb_key);
        result
    }
}

#[cfg(target_os = "windows")]
fn delete_verb(ext: &str) -> Result<(), String> {
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    let ret = unsafe { winapi_reg_delete_tree(HKCU as *mut _, &verb_key_path(ext)) };
    if ret == 0 || ret == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!("移除 .{ext} 右键注册失败（错误码 {ret}）"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn verb_key_path_exact() {
        assert_eq!(
            verb_key_path("png"),
            r"Software\Classes\SystemFileAssociations\.png\shell\FileWorkstation.QuickConvert"
        );
        assert_eq!(
            verb_key_path("pdf"),
            r"Software\Classes\SystemFileAssociations\.pdf\shell\FileWorkstation.QuickConvert"
        );
    }

    #[test]
    fn verb_command_quotes_exe_with_spaces_and_chinese() {
        let exe = Path::new(r"D:\Program Files\文件 工具\FileWorkstation.exe");
        assert_eq!(
            verb_command(exe),
            r#""D:\Program Files\文件 工具\FileWorkstation.exe" --quick-convert --source "%1""#
        );
        // 无空白/引号的路径由 quote_arg 原样返回，不加引号。
        let plain = Path::new(r"C:\app.exe");
        assert_eq!(
            verb_command(plain),
            r#"C:\app.exe --quick-convert --source "%1""#
        );
    }

    #[test]
    fn verb_icon_value_quotes_exe_with_comma_index() {
        // 无空白路径整体引用并带 ,0 索引。
        assert_eq!(
            verb_icon_value(Path::new(r"C:\app.exe")),
            r#""C:\app.exe,0""#
        );
        // 空格/中文路径经 quote_arg 转义后同样整体引用。
        assert_eq!(
            verb_icon_value(Path::new(r"D:\Program Files\文件 工具\FileWorkstation.exe")),
            r#""D:\Program Files\文件 工具\FileWorkstation.exe,0""#
        );
        // 目录名含逗号：逗号在引用内，不会被当作图标索引分隔符（索引为末尾 ,0）。
        assert_eq!(
            verb_icon_value(Path::new(r"D:\a,b\app.exe")),
            r#""D:\a,b\app.exe,0""#
        );
    }

    #[test]
    fn shell_extensions_excludes_txt_includes_pdf_zip() {
        assert!(!SHELL_EXTENSIONS.contains(&"txt"));
        assert!(SHELL_EXTENSIONS.contains(&"pdf"));
        assert!(SHELL_EXTENSIONS.contains(&"zip"));
        assert_eq!(
            SHELL_EXTENSIONS,
            &[
                "png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "mp3", "wav", "flac",
                "aac", "ogg", "opus", "m4a", "mp4", "mkv", "mov", "webm", "avi", "md", "html",
                "htm", "docx", "epub", "pdf", "zip", "tar", "tgz", "gz", "json", "xml", "csv",
                "tsv", "yaml", "yml",
            ]
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn parse_command_exe_round_trips_verb_command() {
        let quoted = Path::new(r"D:\Program Files\文件 工具\FileWorkstation.exe");
        assert_eq!(
            parse_command_exe(&verb_command(quoted)),
            Some(quoted.to_string_lossy().into_owned())
        );
        let plain = Path::new(r"C:\app.exe");
        assert_eq!(
            parse_command_exe(&verb_command(plain)),
            Some(plain.to_string_lossy().into_owned())
        );
        assert_eq!(parse_command_exe(""), None);
    }

    /// HKCU 注册表往返：enable → 断言已注册/路径有效/exe 一致 → disable → 未注册。
    /// 仅在显式 `--ignored` 时运行（会写/删本机 HKCU 的本应用 verb 键）：
    /// `cargo test -p fileworkstation shell_roundtrip -- --ignored --nocapture`
    /// 前置状态保护：若已注册且指向的不是当前测试 exe，立即中止（不销毁
    /// 用户已有的真实注册，如 release 版设置页的启用状态）。断言失败时
    /// 守卫仍执行 disable，守卫失败经 eprintln 可见。注意：进程被强杀
    /// （kill）时 Drop 不执行，注册表可能残留已写入的 verb 键——清理方法：
    /// 在设置页点禁用，或重跑本测试（enable 幂等覆盖后正常 disable）。
    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "writes HKCU; run with --ignored: cargo test -p fileworkstation shell_roundtrip -- --ignored --nocapture"]
    fn shell_roundtrip_enable_disable() {
        struct DisableGuard {
            armed: bool,
        }
        impl Drop for DisableGuard {
            fn drop(&mut self) {
                if self.armed {
                    if let Err(e) = shell_disable() {
                        eprintln!("shell_roundtrip: 守卫清理 disable 失败（注册表可能残留）：{e}");
                    }
                }
            }
        }

        let before = shell_status();
        let current = std::env::current_exe().expect("current_exe");
        if before.registered {
            let same_exe = before
                .exe_path
                .as_deref()
                .is_some_and(registered_path_is_current);
            assert!(
                same_exe,
                "中止：HKCU 已存在指向其它 exe 的注册（exe_path={:?}，当前 exe={}），\
                 为不销毁既有真实注册，本测试拒绝运行；请先在设置页禁用或手动清理后重跑",
                before.exe_path,
                current.to_string_lossy()
            );
        }
        let mut guard = DisableGuard { armed: true };

        let status = shell_enable().expect("enable");
        assert!(status.available);
        assert!(status.registered, "enable 后应已注册：{status:?}");
        assert!(status.path_valid, "注册路径应指向当前 exe：{status:?}");
        assert_eq!(
            status.exe_path.as_deref(),
            Some(current.to_string_lossy().as_ref()),
            "注册表中的 exe 路径应等于当前 exe"
        );
        assert_eq!(status.extensions.len(), SHELL_EXTENSIONS.len());

        shell_disable().expect("disable");
        // 显式 disable 已成功，解除守卫避免 Drop 重复执行（幂等但含糊）。
        guard.armed = false;
        let after = shell_status();
        assert!(!after.registered, "disable 后不应已注册：{after:?}");
        assert!(after.extensions.is_empty(), "disable 后不应残留扩展名：{after:?}");
    }
}
