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
    "zip", "tar", "tgz", "gz", "json", "xml", "csv", "tsv", "yaml", "yml", "ncm", "qmc0", "qmc3",
    "mgg", "mflac", "kgm", "kgma", "vpr", "kwm",
];

/// verb 子键名（shell 下），只删此键、不动同级其它 verb。
const VERB_NAME: &str = "FileWorkstation.QuickConvert";
/// 右键菜单标签（verb 默认值）。
const VERB_LABEL: &str = "使用FileWorkstation转换格式";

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

/// 一个可直接点击转换的子菜单项：id 为 SubCommands 中的键名，format 为目标扩展名
/// （archive 的 extract、pdf 的 txt/pdf 为动作型目标）；None 表示打开界面自定义参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatTarget {
    pub id: &'static str,
    pub label: &'static str,
    pub format: Option<&'static str>,
}

/// 某源扩展名可直接转换到的目标列表（不含与源相同者；自定义参数项恒在末尾）。
pub fn format_targets(ext: &str) -> Vec<FormatTarget> {
    let fmt = |id: &'static str| FormatTarget {
        id,
        label: match id {
            "jpg" => "转换为JPG",
            "png" => "转换为PNG",
            "webp" => "转换为WebP",
            "gif" => "转换为GIF",
            "bmp" => "转换为BMP",
            "tiff" => "转换为TIFF",
            "mp3" => "转换为MP3",
            "aac" => "转换为AAC",
            "ogg" => "转换为OGG",
            "opus" => "转换为Opus",
            "wav" => "转换为WAV",
            "flac" => "转换为FLAC",
            "mp4" => "转换为MP4",
            "mkv" => "转换为MKV",
            "mov" => "转换为MOV",
            "webm" => "转换为WebM",
            "avi" => "转换为AVI",
            "html" => "转换为HTML",
            "md" => "转换为Markdown",
            "txt" => "转换为TXT",
            "json" => "转换为JSON",
            "xml" => "转换为XML",
            "csv" => "转换为CSV",
            "tsv" => "转换为TSV",
            "yaml" => "转换为YAML",
            other => other,
        },
        format: Some(id),
    };
    let mut base: Vec<&'static str> = match ext {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" => {
            vec!["jpg", "png", "webp", "gif", "bmp", "tiff"]
        }
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "opus" | "m4a" => {
            vec!["mp3", "aac", "ogg", "opus", "wav", "flac"]
        }
        "mp4" | "mkv" | "mov" | "webm" | "avi" => vec!["mp4", "mkv", "mov", "webm", "avi"],
        "md" => vec!["html", "txt"],
        "html" | "htm" => vec!["md", "txt"],
        "docx" | "epub" => vec!["txt"],
        "json" | "xml" | "csv" | "tsv" | "yaml" | "yml" => {
            vec!["json", "xml", "csv", "tsv", "yaml"]
        }
        "ncm" | "qmc0" | "qmc3" | "mgg" | "mflac" | "kgm" | "kgma" | "vpr" | "kwm" => {
            vec!["mp3", "flac", "wav"]
        }
        _ => vec![],
    };
    // 与源格式相同者不提供（jpg/jpeg 互为同格式，tif/tiff 互为同格式）
    let same = |id: &str| -> bool {
        id == ext
            || (ext == "jpeg" && id == "jpg")
            || (ext == "jpg" && id == "jpg")
            || (ext == "tif" && id == "tiff")
            || (ext == "tiff" && id == "tiff")
            || (ext == "htm" && id == "html")
            || (ext == "html" && id == "html")
    };
    base.retain(|id| !same(id));
    let mut out: Vec<FormatTarget> = Vec::new();
    if matches!(
        ext,
        "ncm" | "qmc0" | "qmc3" | "mgg" | "mflac" | "kgm" | "kgma" | "vpr" | "kwm"
    ) {
        out.push(FormatTarget {
            id: "original",
            label: "解密为原始格式（自动识别 MP3/FLAC 等）",
            format: Some("original"),
        });
    }
    out.extend(base.iter().map(|id| fmt(id)));
    if ext == "pdf" {
        out.push(FormatTarget {
            id: "txt",
            label: "提取为 TXT 文本",
            format: Some("txt"),
        });
        out.push(FormatTarget {
            id: "pdf",
            label: "压缩 PDF",
            format: Some("pdf"),
        });
    }
    if ["zip", "tar", "tgz", "gz"].contains(&ext) {
        out.push(FormatTarget {
            id: "extract",
            label: "解压到当前文件夹",
            format: Some("extract"),
        });
    }
    out.push(FormatTarget {
        id: "custom",
        label: "自定义参数（打开窗口）...",
        format: None,
    });
    out
}

/// 直转子菜单项的 command 值：无窗口转换，格式不匹配/多文件时应用侧回退到界面。
pub fn format_direct_command(exe: &Path, format: &str) -> String {
    format!(
        "{} --quick-convert-direct --source \"%1\" --format {}",
        quote_arg(&exe.to_string_lossy()),
        format
    )
}

/// 文件夹右键 verb 路径：选中文件夹本身与文件夹内空白处，均打开界面并展开其中文件。
pub fn directory_verb_paths() -> [&'static str; 2] {
    [
        concat!(
            r"Software\Classes\Directory\shell\",
            "FileWorkstation.QuickConvert"
        ),
        concat!(
            r"Software\Classes\Directory\BackGround\shell\",
            "FileWorkstation.QuickConvert"
        ),
    ]
}

/// verb 的 Icon 值：`"<exe>",0`（引用在前、图标索引 ,0 在引号外；
/// 索引写进引号内会被资源管理器当成文件名的一部分而找不到图标）。
/// 路径始终加引用，目录名含逗号也不会被误当索引分隔符。
pub fn verb_icon_value(exe: &Path) -> String {
    let raw = exe.to_string_lossy();
    let quoted = quote_arg(&raw);
    if quoted.len() >= 2 && quoted.starts_with('"') && quoted.ends_with('"') {
        format!("{quoted},0")
    } else {
        format!("\"{quoted}\",0")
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
    let reg = build_registration_reg(&exe);
    run_elevated_reg_import(&reg, true)?;
    Ok(shell_status())
}

#[cfg(target_os = "windows")]
pub fn shell_disable() -> Result<(), String> {
    run_elevated_reg_import(&build_unregistration_reg(), false)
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
#[cfg(target_os = "windows")]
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
fn read_exe_path(_ext: &str) -> Option<String> {
    const HKLM: isize = -2147483646;
    unsafe {
        let mut store_key = std::ptr::null_mut();
        let ret = winapi_reg_open_key(
            HKLM as *mut _,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\CommandStore\shell\FWCustomize\command",
            KEY_READ,
            &mut store_key,
        );
        if ret != 0 || store_key.is_null() {
            return None;
        }
        let value = winapi_reg_query_string(store_key, "");
        winapi_reg_close(store_key);
        value.as_deref().and_then(parse_command_exe)
    }
}

fn reg_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// CommandStore 子项表：(verb 名, MUIVerb 标签, --format 值；None=打开界面)。
fn store_verbs() -> Vec<(String, String, Option<&'static str>)> {
    let mut out: Vec<(String, String, Option<&'static str>)> = Vec::new();
    for f in [
        "jpg", "png", "webp", "gif", "bmp", "tiff", "mp3", "aac", "ogg", "opus", "wav", "flac",
        "mp4", "mkv", "mov", "webm", "avi", "html", "md", "txt", "json", "xml", "csv", "tsv",
        "yaml",
    ] {
        out.push((
            format!("FWConvertTo{}", f.to_uppercase()),
            format!("转换为{}", f.to_uppercase()),
            Some(f),
        ));
    }
    out.push((
        "FWDecryptNcmOriginal".to_string(),
        "解密为原始格式".to_string(),
        Some("original"),
    ));
    out.push((
        "FWDecryptMusicOriginal".to_string(),
        "解密为原始格式".to_string(),
        Some("original"),
    ));
    out.push((
        "FWConvertPdfText".to_string(),
        "提取为 TXT 文本".to_string(),
        Some("txt"),
    ));
    out.push((
        "FWCompressPdf".to_string(),
        "压缩 PDF".to_string(),
        Some("pdf"),
    ));
    out.push((
        "FWExtractArchive".to_string(),
        "解压到当前文件夹".to_string(),
        Some("extract"),
    ));
    out.push((
        "FWCustomize".to_string(),
        "自定义参数（打开窗口）...".to_string(),
        None,
    ));
    out
}

fn parent_subcommands(ext: &str) -> String {
    format_targets(ext)
        .iter()
        .map(|t| match t.format {
            Some("original") if ext == "ncm" => "FWDecryptNcmOriginal".to_string(),
            Some("original") => "FWDecryptMusicOriginal".to_string(),
            Some("txt") if ext == "pdf" => "FWConvertPdfText".to_string(),
            Some("pdf") => "FWCompressPdf".to_string(),
            Some("extract") => "FWExtractArchive".to_string(),
            Some(f) => format!("FWConvertTo{}", f.to_uppercase()),
            None => "FWCustomize".to_string(),
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// 生成完整注册 .reg 内容：先删旧结构（防残留压住级联），再写 CommandStore 子项、
/// 每扩展名父菜单（MUIVerb/Icon/SubCommands）。文件夹右键已按产品决定不再注册（旧项在上方删除段清理）。
pub fn build_registration_reg(exe: &Path) -> String {
    let mut out = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    for ext in SHELL_EXTENSIONS {
        out += &format!(
            "[-HKEY_CURRENT_USER\\Software\\Classes\\SystemFileAssociations\\.{ext}\\shell\\{VERB_NAME}]\r\n"
        );
    }
    for path in directory_verb_paths() {
        out += &format!("[-HKEY_CURRENT_USER\\{path}]\r\n");
    }
    out += "\r\n";
    let icon = verb_icon_value(exe);
    for (id, label, fmt) in store_verbs() {
        let cmd = match fmt {
            Some(f) => format_direct_command(exe, f),
            None => verb_command(exe),
        };
        out += &format!(
            "[HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CommandStore\\shell\\{id}]\r\n\"MUIVerb\"=\"{}\"\r\n\"Icon\"=\"{}\"\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CommandStore\\shell\\{id}\\command]\r\n@=\"{}\"\r\n\r\n",
            reg_escape(&label),
            reg_escape(&icon),
            reg_escape(&cmd)
        );
    }
    for ext in SHELL_EXTENSIONS {
        out += &format!(
            "[HKEY_CURRENT_USER\\Software\\Classes\\SystemFileAssociations\\.{ext}\\shell\\{VERB_NAME}]\r\n\"MUIVerb\"=\"{}\"\r\n\"Icon\"=\"{}\"\r\n\"SubCommands\"=\"{}\"\r\n\r\n",
            reg_escape(VERB_LABEL),
            reg_escape(&icon),
            parent_subcommands(ext)
        );
    }
    out
}

/// 生成注销 .reg 内容：删除 CommandStore 子项与全部父项/文件夹项。
pub fn build_unregistration_reg() -> String {
    let mut out = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    for (id, _, _) in store_verbs() {
        out += &format!(
            "[-HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CommandStore\\shell\\{id}]\r\n"
        );
    }
    for ext in SHELL_EXTENSIONS {
        out += &format!(
            "[-HKEY_CURRENT_USER\\Software\\Classes\\SystemFileAssociations\\.{ext}\\shell\\{VERB_NAME}]\r\n"
        );
    }
    for path in directory_verb_paths() {
        out += &format!("[-HKEY_CURRENT_USER\\{path}]\r\n");
    }
    out
}

/// 以管理员权限导入 .reg（弹 UAC，用户取消则返回错误）。UTF-16LE+BOM 写入临时文件。
/// `expect_present`：导入后关键项应存在（注册=true、注销=false）。提权子进程句柄/退出码
/// 在某些情况下拿不到（如 runas 时 process 为空），此时以注册表实际写入回判为准。
#[cfg(target_os = "windows")]
fn run_elevated_reg_import(content: &str, expect_present: bool) -> Result<(), String> {
    let path = std::env::temp_dir().join("fw-quickconvert-setup.reg");
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    bytes.extend(content.encode_utf16().flat_map(|u| u.to_le_bytes()));
    std::fs::write(&path, &bytes).map_err(|e| format!("写入临时注册表文件失败：{e}"))?;
    #[repr(C)]
    struct ShellExecuteInfoW {
        cb_size: u32,
        f_mask: u32,
        hwnd: *mut std::ffi::c_void,
        verb: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show_cmd: i32,
        instantiate_app: *mut std::ffi::c_void,
        id_list: *mut std::ffi::c_void,
        class: *const u16,
        hkey_class: *mut std::ffi::c_void,
        hot_key: u32,
        icon: *mut std::ffi::c_void,
        process: *mut std::ffi::c_void,
    }
    unsafe extern "system" {
        fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
        fn WaitForSingleObject(handle: *mut std::ffi::c_void, millis: u32) -> u32;
        fn GetExitCodeProcess(handle: *mut std::ffi::c_void, code: *mut u32) -> i32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        fn GetLastError() -> u32;
    }
    let verb: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = "reg.exe".encode_utf16().chain(std::iter::once(0)).collect();
    let params: Vec<u16> = format!("import \"{}\"", path.display())
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        f_mask: 0x2000,
        hwnd: std::ptr::null_mut(),
        verb: verb.as_ptr(),
        file: file.as_ptr(),
        parameters: params.as_ptr(),
        directory: std::ptr::null(),
        show_cmd: 1,
        instantiate_app: std::ptr::null_mut(),
        id_list: std::ptr::null_mut(),
        class: std::ptr::null(),
        hkey_class: std::ptr::null_mut(),
        hot_key: 0,
        icon: std::ptr::null_mut(),
        process: std::ptr::null_mut(),
    };
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        let code = unsafe { GetLastError() };
        return Err(format!(
            "无法导入注册表（错误码 {code}；若刚取消了管理员确认弹窗，请重试并点\"是\"）"
        ));
    }
    unsafe {
        // 提权子进程句柄在个别情形不可用：拿不到退出码时不直接判失败，改看注册表写入结果
        let mut exit_code: u32 = 0;
        let mut got = 0;
        if !info.process.is_null() {
            if WaitForSingleObject(info.process, 0xFFFF_FFFF) == 0 {
                got = GetExitCodeProcess(info.process, &mut exit_code);
            }
            CloseHandle(info.process);
        }
        if got != 0 && exit_code == 0 {
            return Ok(());
        }
        if verb_key_exists(SHELL_EXTENSIONS[0]) == expect_present {
            return Ok(());
        }
        return Err(if got != 0 {
            format!("注册表导入未完成（reg.exe 代码 {exit_code}），关键注册项未写入，请重试。")
        } else {
            "注册表导入未完成，无法确认是否写入。请看下方状态，仍未生效再点一次重新注册。".to_string()
        });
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
        // 索引 ,0 必须在引号外：格式为 "<exe>",0。
        assert_eq!(
            verb_icon_value(Path::new(r"C:\app.exe")),
            r#""C:\app.exe",0"#
        );
        // 空格/中文路径同样整体引用，索引在引号外。
        assert_eq!(
            verb_icon_value(Path::new(r"D:\Program Files\文件 工具\FileWorkstation.exe")),
            r#""D:\Program Files\文件 工具\FileWorkstation.exe",0"#
        );
        // 目录名含逗号：逗号在引用内，索引 ,0 在引号外。
        assert_eq!(
            verb_icon_value(Path::new(r"D:\a,b\app.exe")),
            r#""D:\a,b\app.exe",0"#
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
                "tsv", "yaml", "yml", "ncm", "qmc0", "qmc3", "mgg", "mflac", "kgm", "kgma",
                "vpr", "kwm",
            ]
        );
        assert_eq!(SHELL_EXTENSIONS.len(), 45);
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

    #[test]
    fn format_targets_and_subcommands() {
        // 图片：排除同格式，恒以 custom 收尾
        let png = format_targets("png");
        let ids: Vec<&str> = png.iter().map(|t| t.id).collect();
        assert!(ids.contains(&"jpg") && !ids.contains(&"png"));
        assert_eq!(ids.last(), Some(&"custom"));
        assert_eq!(png.last().unwrap().format, None);
        let reg = build_registration_reg(Path::new(r"C:\app.exe"));
        assert!(reg.contains("FWConvertToJPG"), "{reg}");
        assert!(
            reg.contains("SubCommands\"=\"FWConvertToJPG;FWConvertToWEBP;"),
            "{reg}"
        );
        assert!(reg.contains("FWCustomize"), "{reg}");
        // .png 父项的 SubCommands 不含自身格式（取 .png 父项创建段落检查）
        let png_block = reg
            .split("[HKEY_CURRENT_USER\\Software\\Classes\\SystemFileAssociations\\.png\\shell\\FileWorkstation.QuickConvert]\r\n")
            .nth(1)
            .unwrap_or("");
        let png_block = png_block.split("\r\n\r\n").next().unwrap_or("");
        assert!(png_block.contains("FWConvertToJPG"), "{png_block}");
        assert!(!png_block.contains("FWConvertToPNG"), "{png_block}");
        // jpg 源不提供 jpg 目标
        assert!(!format_targets("jpg").iter().any(|t| t.id == "jpg"));
        // docx 只有 txt + custom
        let docx = format_targets("docx");
        assert_eq!(docx.len(), 2);
        assert_eq!(docx[0].id, "txt");
        // pdf 两个动作型目标
        let pdf = format_targets("pdf");
        assert_eq!(pdf.len(), 3);
        assert_eq!(pdf[0].label, "提取为 TXT 文本");
        assert_eq!(pdf[1].format, Some("pdf"));
        // zip 只有解压 + custom
        let zip = format_targets("zip");
        assert_eq!(zip[0].format, Some("extract"));
        // ncm：首项解密原始格式，中间 MP3/FLAC/WAV，末项 custom
        let ncm = format_targets("ncm");
        assert_eq!(ncm[0].id, "original");
        assert_eq!(ncm[0].format, Some("original"));
        assert_eq!(ncm.last().unwrap().id, "custom");
        assert_eq!(ncm.last().unwrap().format, None);
        let ncm_ids: Vec<&str> = ncm.iter().map(|t| t.id).collect();
        assert_eq!(ncm_ids, vec!["original", "mp3", "flac", "wav", "custom"]);
        let subs = parent_subcommands("ncm");
        assert!(subs.contains("FWDecryptNcmOriginal"), "{subs}");
        assert!(subs.contains("FWConvertToMP3"), "{subs}");
        assert!(reg.contains(".ncm"), "{reg}");
        assert!(reg.contains("FWDecryptNcmOriginal"), "{reg}");
        assert!(reg.contains("--format original"), "{reg}");
        // QQ/酷狗/酷我加密扩展名与 ncm 同型
        for ext in ["mflac", "kgm", "kwm"] {
            let targets = format_targets(ext);
            let ids: Vec<&str> = targets.iter().map(|t| t.id).collect();
            assert_eq!(targets[0].id, "original", "{ext}");
            assert_eq!(targets[0].format, Some("original"), "{ext}");
            assert_eq!(ids, vec!["original", "mp3", "flac", "wav", "custom"], "{ext}");
            assert_eq!(targets.last().unwrap().format, None, "{ext}");
            let subs = parent_subcommands(ext);
            assert!(subs.contains("FWDecryptMusicOriginal"), "{ext}: {subs}");
            assert!(subs.contains("FWConvertToMP3"), "{ext}: {subs}");
            assert!(reg.contains(&format!(".{ext}")), "{ext}: {reg}");
            assert!(reg.contains("FWDecryptMusicOriginal"), "{reg}");
        }
        // 直转命令：exe 引用 + %1 + format
        let cmd = format_direct_command(Path::new(r"D: bpp.exe"), "jpg");
        assert_eq!(
            cmd,
            r#""D: bpp.exe" --quick-convert-direct --source "%1" --format jpg"#
        );
        // 文件夹 verb 两条路径齐备
        assert_eq!(directory_verb_paths().len(), 2);
        assert!(directory_verb_paths()[1].contains("BackGround"));
    }

}
