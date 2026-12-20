use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// 快速转换批次：存在的文件路径与逐条错误（不存在/非文件/缺值），字段名与前端载荷一致。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct QuickBatch {
    pub files: Vec<String>,
    pub errors: Vec<String>,
}

/// 解析快速转换参数协议：`--quick-convert --source <path>...`（`--source` 可重复，
/// 每次其后可跟一个或多个路径）。返回是否带 `--quick-convert` 及批次；未带时
/// 忽略其余参数。路径按原样保留：存在且为文件才进 `files`，其余进 `errors`；
/// 重复（存在或不存在）只记一次、保首次顺序。`--source` 缺值或后跟另一个
/// `--` 参数时记一条 `--source` 错误，不中断整批。
pub fn parse_quick_args(args: &[std::ffi::OsString]) -> (bool, QuickBatch) {
    let quick = args.iter().any(|a| a.to_str() == Some("--quick-convert"));
    if !quick {
        return (false, QuickBatch::default());
    }
    let mut batch = QuickBatch::default();
    let mut seen: HashSet<String> = HashSet::new();
    let mut i = 0;
    while i < args.len() {
        if args[i].to_str() != Some("--source") {
            i += 1;
            continue;
        }
        i += 1;
        let mut consumed_any = false;
        while i < args.len() {
            let value = &args[i];
            if value.to_str().is_some_and(|s| s.starts_with("--")) {
                break;
            }
            consumed_any = true;
            let path_str = value.to_string_lossy().into_owned();
            if seen.insert(path_str.clone()) {
                if Path::new(value).is_file() {
                    batch.files.push(path_str);
                } else {
                    batch.errors.push(path_str);
                }
            }
            i += 1;
        }
        if !consumed_any {
            batch.errors.push("--source".to_string());
        }
    }
    (true, batch)
}

/// 直转请求（无窗口）：`--quick-convert-direct --source <path> --format <ext>`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectRequest {
    pub sources: Vec<String>,
    pub format: String,
}

/// 解析直转参数。无该标志、缺 format 或缺 source 时返回 None（走普通流程）。
pub fn parse_direct_args(args: &[std::ffi::OsString]) -> Option<DirectRequest> {
    if !args.iter().any(|a| a.to_str() == Some("--quick-convert-direct")) {
        return None;
    }
    let mut sources: Vec<String> = Vec::new();
    let mut format: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].to_str() {
            Some("--source") => {
                i += 1;
                while i < args.len() {
                    let value = &args[i];
                    if value.to_str().is_some_and(|s| s.starts_with("--")) {
                        break;
                    }
                    let s = value.to_string_lossy().into_owned();
                    if !sources.contains(&s) {
                        sources.push(s);
                    }
                    i += 1;
                }
            }
            Some("--format") => {
                i += 1;
                if i < args.len()
                    && !args[i].to_str().is_some_and(|s| s.starts_with("--"))
                {
                    format = Some(
                        args[i]
                            .to_string_lossy()
                            .trim()
                            .trim_start_matches('.')
                            .to_ascii_lowercase(),
                    );
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    match (format, sources.is_empty()) {
        (Some(f), false) if !f.is_empty() => Some(DirectRequest {
            sources,
            format: f,
        }),
        _ => None,
    }
}

/// 目录来源展开：errors 中是目录的路径改为其直属文件（按名排序），
/// 其余错误原样保留。右键文件夹时菜单传文件夹路径，由此变成批量文件。
pub fn expand_source_directories(batch: &QuickBatch) -> QuickBatch {
    let mut out = QuickBatch {
        files: batch.files.clone(),
        errors: Vec::new(),
    };
    for e in &batch.errors {
        let p = Path::new(e);
        if p.is_dir() {
            let mut names: Vec<PathBuf> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(p) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        names.push(path);
                    }
                }
            }
            names.sort();
            for path in names {
                let s = path.to_string_lossy().into_owned();
                if !out.files.contains(&s) {
                    out.files.push(s);
                }
            }
        } else if !out.errors.contains(e) {
            out.errors.push(e.clone());
        }
    }
    out
}

fn parent_or_out_dir(input: &Path, out_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = out_dir {
        return dir.to_path_buf();
    }
    input
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn file_stem_string(input: &Path) -> String {
    input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "file".to_string())
}

/// 输出文件命名：目录为 `out_dir` 或输入父目录，名为 `{stem}_converted.{ext}`；
/// 已存在且不允许覆盖时依次改用 `{stem}_converted_1.{ext}`、`_2`…
pub fn resolve_unique_output(
    input: &Path,
    target_ext: &str,
    out_dir: Option<&Path>,
    allow_overwrite: bool,
) -> PathBuf {
    let ext = target_ext.trim_start_matches('.');
    let suffix = if ext.is_empty() {
        String::new()
    } else {
        format!(".{ext}")
    };
    let dir = parent_or_out_dir(input, out_dir);
    let stem = file_stem_string(input);
    let candidate = dir.join(format!("{stem}_converted{suffix}"));
    if allow_overwrite || !candidate.exists() {
        return candidate;
    }
    let mut n = 1u32;
    loop {
        let candidate = dir.join(format!("{stem}_converted_{n}{suffix}"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// 解压目标目录命名：名为 `{stem}`（目录为 `out_dir` 或输入父目录），
/// 冲突时依次改用 `{stem}_1`、`_2`…
pub fn resolve_unique_dir(input: &Path, out_dir: Option<&Path>) -> PathBuf {
    let dir = parent_or_out_dir(input, out_dir);
    let stem = file_stem_string(input);
    let candidate = dir.join(&stem);
    if !candidate.exists() {
        return candidate;
    }
    let mut n = 1u32;
    loop {
        let candidate = dir.join(format!("{stem}_{n}"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// 快速转换分发种类：由「输入分类 + 目标扩展名」决定走哪个引擎、做哪种操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickDispatchKind {
    Image,
    Audio,
    Video,
    Data,
    Document,
    PdfToText,
    PdfCompress,
    ArchiveExtract,
    /// 解密为原始格式（目标 "original"，仅 Audio 分类 + 加密源 NCM/QQ/酷狗/酷我时成立，上层分流）。
    NcmOriginal,
}

/// 分类映射（`target_ext` 去点并转小写后匹配）：image→[jpg,png,webp,gif,bmp,tiff]；
/// audio→[mp3,aac,ogg,opus,wav,flac]；video→[mp4,mkv,mov,webm,avi]；
/// data→[json,xml,csv,tsv,yaml]；document→[html,md,txt]；pdf→txt（提文本）/pdf（压缩）；
/// archive→extract（解压）。Font/Other 与不在映射内的扩展名返回 `None`。
pub fn quick_dispatch_kind(
    category: fw_error::Category,
    target_ext: &str,
) -> Option<QuickDispatchKind> {
    let ext = target_ext
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    let kind = match category {
        fw_error::Category::Image => match ext.as_str() {
            "jpg" | "png" | "webp" | "gif" | "bmp" | "tiff" => QuickDispatchKind::Image,
            _ => return None,
        },
        fw_error::Category::Audio => match ext.as_str() {
            "mp3" | "aac" | "ogg" | "opus" | "wav" | "flac" => QuickDispatchKind::Audio,
            // original 对 NCM 和三平台加密音乐共用，上层按 detected_format 再分流
            "original" => QuickDispatchKind::NcmOriginal,
            _ => return None,
        },
        fw_error::Category::Video => match ext.as_str() {
            "mp4" | "mkv" | "mov" | "webm" | "avi" => QuickDispatchKind::Video,
            _ => return None,
        },
        fw_error::Category::Data => match ext.as_str() {
            "json" | "xml" | "csv" | "tsv" | "yaml" => QuickDispatchKind::Data,
            _ => return None,
        },
        fw_error::Category::Document => match ext.as_str() {
            "html" | "md" | "txt" => QuickDispatchKind::Document,
            _ => return None,
        },
        fw_error::Category::Pdf => match ext.as_str() {
            "txt" => QuickDispatchKind::PdfToText,
            "pdf" => QuickDispatchKind::PdfCompress,
            _ => return None,
        },
        fw_error::Category::Archive => match ext.as_str() {
            "extract" => QuickDispatchKind::ArchiveExtract,
            _ => return None,
        },
        fw_error::Category::Font | fw_error::Category::Other => return None,
    };
    Some(kind)
}

/// Windows 命令行引用：含空白或引号时加双引号，内部引号转义为 `\"`，
/// 引号前与结尾的反斜杠按解析规则加倍；否则原样返回，空串返回 `""`。
pub fn quote_arg(s: &str) -> String {
    if !s.is_empty() && !s.chars().any(|c| c == '"' || c.is_whitespace()) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    let mut pending_backslashes = 0usize;
    for c in s.chars() {
        match c {
            '\\' => pending_backslashes += 1,
            '"' => {
                for _ in 0..(2 * pending_backslashes + 1) {
                    out.push('\\');
                }
                out.push('"');
                pending_backslashes = 0;
            }
            _ => {
                for _ in 0..pending_backslashes {
                    out.push('\\');
                }
                pending_backslashes = 0;
                out.push(c);
            }
        }
    }
    for _ in 0..(2 * pending_backslashes) {
        out.push('\\');
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn os(s: &str) -> OsString {
        OsString::from(s)
    }

    fn os_path(p: &Path) -> OsString {
        p.as_os_str().to_os_string()
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "fw_quick_args_test_{tag}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(p: &Path) {
        std::fs::write(p, b"x").unwrap();
    }

    fn cleanup(dir: &Path) {
        let _ = std::fs::remove_dir_all(dir);
    }

    fn argv(parts: Vec<OsString>) -> Vec<OsString> {
        let mut v = vec![os("test.exe")];
        v.extend(parts);
        v
    }

    #[test]
    fn exe_path_argv0_recognized() {
        // 二次唤起的真实 argv 形状：argv[0] 为完整 exe 路径（可能含空格），
        // 其后才是 --quick-convert 与 --source 多文件。
        let dir = temp_dir("argv0");
        let a = dir.join("中文 文件 (1).png");
        let b = dir.join("b.txt");
        touch(&a);
        touch(&b);
        let a_s = a.to_string_lossy().into_owned();
        let b_s = b.to_string_lossy().into_owned();

        let args = vec![
            os(r"C:\Program Files\FileWorkstation\FileWorkstation.exe"),
            os("--quick-convert"),
            os("--source"),
            os_path(&a),
            os("--source"),
            os_path(&b),
        ];
        let (quick, batch) = parse_quick_args(&args);
        assert!(quick);
        assert_eq!(batch.files, vec![a_s, b_s]);
        assert!(batch.errors.is_empty());

        // argv[0] 为 exe 路径、无快速参数的普通启动形状不误判。
        let (quick, batch) = parse_quick_args(&[os(r"C:\Program Files\FileWorkstation\FileWorkstation.exe")]);
        assert!(!quick);
        assert!(batch.files.is_empty());
        assert!(batch.errors.is_empty());
        cleanup(&dir);
    }

    #[test]
    fn duplicate_source_deduped_keeping_order() {
        let dir = temp_dir("dup");
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        touch(&a);
        touch(&b);
        let a_s = a.to_string_lossy().into_owned();
        let b_s = b.to_string_lossy().into_owned();

        let args = argv(vec![
            os("--quick-convert"),
            os("--source"),
            os_path(&a),
            os("--source"),
            os_path(&b),
            os("--source"),
            os_path(&a),
        ]);
        let (quick, batch) = parse_quick_args(&args);
        assert!(quick);
        assert_eq!(batch.files, vec![a_s, b_s]);
        assert!(batch.errors.is_empty());
        cleanup(&dir);
    }

    #[test]
    fn multiple_paths_after_single_source() {
        let dir = temp_dir("multi");
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        touch(&a);
        touch(&b);
        let a_s = a.to_string_lossy().into_owned();
        let b_s = b.to_string_lossy().into_owned();

        let args = argv(vec![
            os("--quick-convert"),
            os("--source"),
            os_path(&a),
            os_path(&b),
        ]);
        let (quick, batch) = parse_quick_args(&args);
        assert!(quick);
        assert_eq!(batch.files, vec![a_s, b_s]);
        assert!(batch.errors.is_empty());
        cleanup(&dir);
    }

    #[test]
    fn nonexistent_and_directory_paths_go_to_errors() {
        let dir = temp_dir("missing");
        let missing = dir.join("nope.txt");
        let subdir = dir.join("subdir");
        std::fs::create_dir(&subdir).unwrap();
        let a = dir.join("a.txt");
        touch(&a);
        let missing_s = missing.to_string_lossy().into_owned();
        let subdir_s = subdir.to_string_lossy().into_owned();
        let a_s = a.to_string_lossy().into_owned();

        let args = argv(vec![
            os("--quick-convert"),
            os("--source"),
            os_path(&missing),
            os("--source"),
            os_path(&subdir),
            os("--source"),
            os_path(&a),
        ]);
        let (quick, batch) = parse_quick_args(&args);
        assert!(quick);
        assert_eq!(batch.files, vec![a_s]);
        assert_eq!(batch.errors, vec![missing_s, subdir_s]);
        cleanup(&dir);
    }

    #[test]
    fn chinese_and_spaces_path_recognized() {
        let dir = temp_dir("cn");
        let f = dir.join("中文 文件 (1).png");
        touch(&f);
        let f_s = f.to_string_lossy().into_owned();

        let args = argv(vec![os("--quick-convert"), os("--source"), os_path(&f)]);
        let (quick, batch) = parse_quick_args(&args);
        assert!(quick);
        assert_eq!(batch.files, vec![f_s]);
        assert!(batch.errors.is_empty());
        cleanup(&dir);
    }

    #[test]
    fn non_quick_args_return_false() {
        let (quick, batch) = parse_quick_args(&argv(vec![]));
        assert!(!quick);
        assert!(batch.files.is_empty());
        assert!(batch.errors.is_empty());

        // --source without --quick-convert is ignored entirely.
        let (quick, batch) = parse_quick_args(&argv(vec![os("--source"), os("x.txt")]));
        assert!(!quick);
        assert!(batch.files.is_empty());
        assert!(batch.errors.is_empty());
    }

    #[test]
    fn missing_source_value_goes_to_errors_without_panic() {
        // --source at end of argv.
        let (quick, batch) = parse_quick_args(&argv(vec![os("--quick-convert"), os("--source")]));
        assert!(quick);
        assert!(batch.files.is_empty());
        assert_eq!(batch.errors, vec!["--source".to_string()]);

        // --source followed by another -- flag.
        let (quick, batch) = parse_quick_args(&argv(vec![
            os("--quick-convert"),
            os("--source"),
            os("--other-flag"),
        ]));
        assert!(quick);
        assert!(batch.files.is_empty());
        assert_eq!(batch.errors, vec!["--source".to_string()]);
    }

    #[test]
    fn resolve_unique_output_naming() {
        let dir = temp_dir("resolve");
        let input = dir.join("a.png");

        assert_eq!(
            resolve_unique_output(&input, "jpg", None, false),
            dir.join("a_converted.jpg")
        );

        touch(&dir.join("a_converted.jpg"));
        assert_eq!(
            resolve_unique_output(&input, "jpg", None, false),
            dir.join("a_converted_1.jpg")
        );

        touch(&dir.join("a_converted_1.jpg"));
        assert_eq!(
            resolve_unique_output(&input, "jpg", None, false),
            dir.join("a_converted_2.jpg")
        );

        // allow_overwrite returns the plain name even though it exists.
        assert_eq!(
            resolve_unique_output(&input, "jpg", None, true),
            dir.join("a_converted.jpg")
        );

        // out_dir override wins over the input parent.
        let out = dir.join("out");
        std::fs::create_dir(&out).unwrap();
        assert_eq!(
            resolve_unique_output(&input, "jpg", Some(&out), false),
            out.join("a_converted.jpg")
        );
        cleanup(&dir);
    }

    #[test]
    fn resolve_unique_dir_naming() {
        let dir = temp_dir("resolvedir");
        let input = dir.join("archive.zip");

        assert_eq!(resolve_unique_dir(&input, None), dir.join("archive"));

        std::fs::create_dir(dir.join("archive")).unwrap();
        assert_eq!(resolve_unique_dir(&input, None), dir.join("archive_1"));

        std::fs::create_dir(dir.join("archive_1")).unwrap();
        assert_eq!(resolve_unique_dir(&input, None), dir.join("archive_2"));

        let out = dir.join("out");
        std::fs::create_dir(&out).unwrap();
        assert_eq!(resolve_unique_dir(&input, Some(&out)), out.join("archive"));
        cleanup(&dir);
    }

    #[test]
    fn quick_dispatch_kind_mapping() {
        use fw_error::Category;
        // 图片 -> jpg
        assert_eq!(
            quick_dispatch_kind(Category::Image, "jpg"),
            Some(QuickDispatchKind::Image)
        );
        assert_eq!(
            quick_dispatch_kind(Category::Audio, "mp3"),
            Some(QuickDispatchKind::Audio)
        );
        // 音频 + original = NCM 解密原始格式（仅 ncm 源时上层放行）
        assert_eq!(
            quick_dispatch_kind(Category::Audio, "original"),
            Some(QuickDispatchKind::NcmOriginal)
        );
        assert_eq!(quick_dispatch_kind(Category::Image, "original"), None);
        assert_eq!(quick_dispatch_kind(Category::Audio, "root"), None);
        assert_eq!(
            quick_dispatch_kind(Category::Video, "mp4"),
            Some(QuickDispatchKind::Video)
        );
        assert_eq!(
            quick_dispatch_kind(Category::Data, "json"),
            Some(QuickDispatchKind::Data)
        );
        assert_eq!(
            quick_dispatch_kind(Category::Document, "txt"),
            Some(QuickDispatchKind::Document)
        );
        assert_eq!(
            quick_dispatch_kind(Category::Pdf, "txt"),
            Some(QuickDispatchKind::PdfToText)
        );
        assert_eq!(
            quick_dispatch_kind(Category::Pdf, "pdf"),
            Some(QuickDispatchKind::PdfCompress)
        );
        assert_eq!(
            quick_dispatch_kind(Category::Archive, "extract"),
            Some(QuickDispatchKind::ArchiveExtract)
        );
        // 字体不支持任何快速转换（含 txt）
        assert_eq!(quick_dispatch_kind(Category::Font, "txt"), None);
        // 未知 / 跨分类目标扩展名
        assert_eq!(quick_dispatch_kind(Category::Image, "xyz"), None);
        assert_eq!(quick_dispatch_kind(Category::Audio, "mp4"), None);
        assert_eq!(quick_dispatch_kind(Category::Pdf, "md"), None);
        assert_eq!(quick_dispatch_kind(Category::Archive, "zip"), None);
        assert_eq!(quick_dispatch_kind(Category::Other, "jpg"), None);
    }

    #[test]
    fn quote_arg_cases() {
        // Plain string stays unchanged.
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg(r"C:\Users\me\a.txt"), r"C:\Users\me\a.txt");

        // Space triggers quoting.
        assert_eq!(quote_arg("a b"), r#""a b""#);
        assert_eq!(
            quote_arg(r"C:\Program Files\app.exe"),
            r#""C:\Program Files\app.exe""#
        );

        // Embedded quote is escaped.
        assert_eq!(quote_arg(r#"a"b"#), r#""a\"b""#);

        // Backslash before a quote is doubled, quote escaped.
        assert_eq!(quote_arg(r#"a\"b"#), r#""a\\\"b""#);

        // Trailing backslash is doubled before the closing quote.
        assert_eq!(quote_arg(r#"C:\Program Files\"#), r#""C:\Program Files\\""#);

        // Empty string quotes to "".
        assert_eq!(quote_arg(""), "\"\"");
    }

    #[test]
    fn parse_direct_args_basic_and_missing() {
        let args: Vec<std::ffi::OsString> = vec![
            "app.exe".into(), "--quick-convert-direct".into(), "--source".into(), "C: b.png".into(), "--format".into(), ".JPG".into(),
        ];
        let d = parse_direct_args(&args).expect("direct");
        assert_eq!(d.format, "jpg");
        assert_eq!(d.sources, vec!["C: b.png".to_string()]);
        // 无 flag / 缺 format → None
        assert!(parse_direct_args(&["--quick-convert".into()]).is_none());
        let no_fmt: Vec<std::ffi::OsString> = vec!["--quick-convert-direct".into(), "--source".into(), "x.png".into()];
        assert!(parse_direct_args(&no_fmt).is_none());
    }

    #[test]
    fn expand_directories_to_child_files() {
        let dir = std::env::temp_dir().join(format!("fw_qargs_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("b.txt"), b"b").unwrap();
        std::fs::write(dir.join("a.txt"), b"a").unwrap();
        std::fs::write(dir.join("sub").join("inner.txt"), b"i").unwrap();
        let batch = QuickBatch { files: vec![], errors: vec![dir.to_string_lossy().into_owned(), "C:
ope_missing_xyz.txt".to_string()] };
        let out = expand_source_directories(&batch);
        assert_eq!(out.files.len(), 2, "{:?}", out.files);
        assert!(out.files[0].ends_with("a.txt") && out.files[1].ends_with("b.txt"));
        assert_eq!(out.errors, vec!["C:
ope_missing_xyz.txt".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

}
