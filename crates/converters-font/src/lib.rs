//! 字体信息识别：SFNT（TTF/OTF/TTC）用 ttf-parser 真解析；
//! WOFF/WOFF2 容器 ttf-parser 明确不支持，只报格式与体积，不伪造字体名（任务书 3.3）。

use fw_error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontInfo {
    pub path: String,
    pub format: String,
    pub size_bytes: u64,
    /// SFNT 解析出的字体名（WOFF/WOFF2 为 None，如实标注不支持解析）
    pub family_name: Option<String>,
    pub subfamily: Option<String>,
    pub full_name: Option<String>,
    pub outline_format: Option<String>,
    pub glyph_count: Option<u32>,
    pub units_per_em: Option<u16>,
    pub supported: bool,
    pub note: String,
}

pub fn font_info(path: &Path) -> AppResult<FontInfo> {
    if !path.exists() {
        return Err(AppError::FileNotFound(path.to_path_buf()));
    }
    let data = std::fs::read(path)?;
    let size = data.len() as u64;
    let pstr = path.to_string_lossy().into_owned();

    // magic 判定
    let magic = if data.len() >= 4 { &data[..4] } else { &[] };
    let is_woff = magic == b"wOFF";
    let is_woff2 = magic == b"wOF2";
    if is_woff || is_woff2 {
        return Ok(FontInfo {
            path: pstr,
            format: if is_woff2 { "woff2".into() } else { "woff".into() },
            size_bytes: size,
            family_name: None,
            subfamily: None,
            full_name: None,
            outline_format: None,
            glyph_count: None,
            units_per_em: None,
            supported: false,
            note: "WOFF/WOFF2 为压缩容器，ttf-parser 不解析容器；仅识别格式。需字体名请先转 TTF/OTF（本工具不伪造未解析信息）。"
                .into(),
        });
    }

    // TTC 集合：取第一个 face，并报告集合数量
    let face_count = ttf_parser::fonts_in_collection(&data).unwrap_or(1).max(1);
    let face = ttf_parser::Face::parse(&data, 0).map_err(|e| AppError::Engine {
        engine: "font(ttf-parser)".into(),
        message: format!("不是可解析的 SFNT 字体（TTF/OTF/TTC 均失败）: {e:?}"),
    })?;

    // Names 是可迭代集合；精确语言标签不直接暴露时退回任一该 name_id 的首个值
    // name_id 常量：Family=1(Subfamily=2, FullName=4)，用裸 u16 避免版本常量改名风险。
    // 语言优先级（Phase 5 P2-5）：zh-CN(0x0804) → zh-TW(0x0404) → en-US(0x0409) → 任意 Unicode。
    let name = |id: u16| -> Option<String> {
        let candidates: Vec<_> = face
            .names()
            .into_iter()
            .filter(|n| n.name_id == id && n.to_string().is_some())
            .collect();
        for lang in [0x0804u16, 0x0404, 0x0409] {
            if let Some(n) = candidates.iter().find(|n| n.language_id == lang) {
                return n.to_string();
            }
        }
        candidates.first().and_then(|n| n.to_string())
    };

    Ok(FontInfo {
        path: pstr,
        format: if face_count > 1 { "ttc".to_string() } else { "sfnt".to_string() },
        size_bytes: size,
        family_name: name(1u16),
        subfamily: name(2u16),
        full_name: name(4u16),
        outline_format: Some("TrueType/OpenType (glyf/CFF 由表决定)".to_string()),
        glyph_count: Some(face.number_of_glyphs() as u32),
        units_per_em: Some(face.units_per_em()),
        supported: true,
        note: if face_count > 1 {
            format!("TrueType 集合共 {face_count} 个 face，以上为第 1 个")
        } else {
            "SFNT 已真实解析".into()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_font_or_skip() {
        // Windows 自带字体优先找真实 TTF 验证；找不到则跳过（不伪造通过）
        let candidates = [
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\tahoma.ttf",
        ];
        let found = candidates.iter().find(|p| Path::new(p).exists());
        let Some(p) = found else {
            eprintln!("skip: no system TTF found");
            return;
        };
        let info = font_info(Path::new(p)).unwrap();
        assert!(info.supported);
        assert!(info.family_name.is_some(), "应解析出家族名: {info:?}");
        assert!(info.glyph_count.unwrap_or(0) > 0);
    }

    #[test]
    fn woff2_magic_only_recognized() {
        let dir = std::env::temp_dir().join("fw_font_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("fake.woff2");
        let mut bytes = b"wOF2".to_vec();
        bytes.extend_from_slice(&[0u8; 64]);
        std::fs::write(&p, bytes).unwrap();
        let info = font_info(&p).unwrap();
        assert!(!info.supported);
        assert_eq!(info.format, "woff2");
        assert!(info.family_name.is_none());
    }
}
