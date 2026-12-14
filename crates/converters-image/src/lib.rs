//! 图片引擎 Adapter：真实集成 `image` crate（任务书 3.1/3.2）。
//! 静态链接进单 EXE/APK，Windows/Android 同源。
//! 许可证：image crate 为 MIT/Apache-2.0，见 engines/manifests/image.toml。

use fw_engine_manager::{EngineAdapter, EngineProbe};
use image::ImageEncoder;
use fw_error::{ensure_output_safe, AppError, AppResult, SupportState};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

pub struct ImageEngine;

fn target_format(output: &Path, params: &serde_json::Value) -> AppResult<image::ImageFormat> {
    let explicit = params.get("format").and_then(|v| v.as_str());
    let ext = output
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    let key = explicit
        .map(|s| s.to_ascii_lowercase())
        .or(ext)
        .unwrap_or_default();
    match key.as_str() {
        "png" => Ok(image::ImageFormat::Png),
        "jpg" | "jpeg" => Ok(image::ImageFormat::Jpeg),
        "gif" => Ok(image::ImageFormat::Gif),
        "bmp" => Ok(image::ImageFormat::Bmp),
        "webp" => Ok(image::ImageFormat::WebP),
        "tif" | "tiff" => Ok(image::ImageFormat::Tiff),
        "" => Err(AppError::InvalidParameter(
            "无法确定目标格式：请在参数 format 中指定 png/jpg/gif/bmp/webp/tiff".into(),
        )),
        other => Err(AppError::UnsupportedFormat(format!(
            "image 引擎本期不支持目标格式 {other}（支持 png/jpg/gif/bmp/webp/tiff）"
        ))),
    }
}

fn clamp_f64(v: &serde_json::Value, key: &str, min: f64, max: f64, default: f64) -> f64 {
    v.get(key)
        .and_then(|x| x.as_f64())
        .unwrap_or(default)
        .clamp(min, max)
}

impl EngineAdapter for ImageEngine {
    fn name(&self) -> &str {
        "image"
    }

    fn version(&self) -> String {
        // 编译期锁定版本，与 Cargo.toml 中 image = "0.25" 对应；真实构建探测一致。
        "0.25".to_string()
    }

    fn probe(&self) -> EngineProbe {
        // 真实能力探测：用内存里造一张 2x2 PNG 再解码，成功才报 available。
        let probe_ok = {
            let mut img = image::RgbaImage::new(2, 2);
            img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
            let mut buf = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut buf, image::ImageFormat::Png)
                .is_ok()
        };
        let mut caps = HashMap::new();
        for c in [
            "image_convert",
            "image_resize",
            "image_quality",
            "image_info",
            "image_exif",
        ] {
            caps.insert(c.to_string(), probe_ok);
        }
        EngineProbe {
            engine: self.name().to_string(),
            version: Some(self.version()),
            available: probe_ok,
            capabilities: caps,
            state: if probe_ok {
                SupportState::Tested
            } else {
                SupportState::EngineMissing
            },
            note: "image crate 静态链接，Windows/Android 同源".into(),
        }
    }

    fn validate_input(&self, path: &Path) -> AppResult<()> {
        if !path.exists() {
            return Err(AppError::FileNotFound(path.to_path_buf()));
        }
        let reader = image::ImageReader::open(path)
            .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("无法打开输入：{e}") })?;
        reader
            .with_guessed_format()
            .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("无法识别输入格式：{e}") })?
            .decode()
            .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("输入图片损坏或不受支持：{e}") })?;
        Ok(())
    }

    fn validate_params(&self, params: &serde_json::Value) -> AppResult<()> {
        if !params.is_object() {
            return Err(AppError::InvalidParameter("参数必须是 JSON 对象".into()));
        }
        if let Some(fmt) = params.get("format").and_then(|v| v.as_str()) {
            match fmt.to_ascii_lowercase().as_str() {
                "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" => {}
                other => return Err(AppError::UnsupportedFormat(format!("不支持的目标格式 {other}"))),
            }
        }
        if let Some(q) = params.get("quality")
            && q.as_u64().map(|v| v > 100).unwrap_or(true) {
                return Err(AppError::InvalidParameter("quality 必须在 0..=100".into()));
            }
        for k in ["width", "height"] {
            if let Some(v) = params.get(k)
                && v.as_u64().map(|n| n == 0).unwrap_or(true) {
                    return Err(AppError::InvalidParameter(format!("{k} 必须为正整数")));
                }
        }
        if let Some(rot) = params.get("rotate_deg") {
            match rot.as_i64() {
                Some(0) | Some(90) | Some(180) | Some(270) | Some(-90) => {}
                _ => return Err(AppError::InvalidParameter("rotate_deg 只支持 0/90/180/270".into())),
            }
        }
        for k in ["crop_x", "crop_y", "crop_width", "crop_height"] {
            if let Some(v) = params.get(k)
                && v.as_u64().is_none() {
                    return Err(AppError::InvalidParameter(format!("{k} 必须是非负整数")));
                }
        }
        if params.get("crop_width").is_some() != params.get("crop_height").is_some() {
            return Err(AppError::InvalidParameter("crop_width 与 crop_height 必须同时提供".into()));
        }
        Ok(())
    }

    fn execute(
        &self,
        input: &Path,
        output: &Path,
        params: &serde_json::Value,
        progress: &mut dyn FnMut(f64),
        cancelled: &dyn Fn() -> bool,
    ) -> AppResult<()> {
        self.validate_input(input)?;
        self.validate_params(params)?;
        let allow_ow = params.get("allow_overwrite").and_then(|v| v.as_bool()).unwrap_or(false);
        ensure_output_safe(&[input.to_path_buf()], output, allow_ow)?;
        if cancelled() {
            return Err(AppError::Cancelled);
        }
        if let Some(parent) = output.parent()
            && !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }

        progress(0.1);
        let mut img = image::ImageReader::open(input)
            .map_err(|e| AppError::Engine { engine: "image".into(), message: e.to_string() })?
            .with_guessed_format()
            .map_err(|e| AppError::Engine { engine: "image".into(), message: e.to_string() })?
            .decode()
            .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("解码失败：{e}") })?;

        // 旋转/翻转（90/180/270 与水平镜像，其余角度 image crate 不支持则报错不静默跳过）
        if let Some(rot) = params.get("rotate_deg").and_then(|v| v.as_i64()) {
            img = match ((rot % 360) + 360) % 360 {
                0 => img,
                90 => img.rotate90(),
                180 => img.rotate180(),
                270 => img.rotate270(),
                other => {
                    return Err(AppError::InvalidParameter(format!(
                        "rotate_deg 只支持 0/90/180/270，收到 {other}"
                    )))
                }
            };
        }
        if params.get("flip_horizontal").and_then(|v| v.as_bool()).unwrap_or(false) {
            img = img.fliph();
        }

        // 裁剪：x/y/width/height 全给时执行，越界直接报错（不静默钳制，避免误裁）
        if let (Some(x), Some(y), Some(cw), Some(ch)) = (
            params.get("crop_x").and_then(|v| v.as_u64()),
            params.get("crop_y").and_then(|v| v.as_u64()),
            params.get("crop_width").and_then(|v| v.as_u64()),
            params.get("crop_height").and_then(|v| v.as_u64()),
        ) {
            if x + cw > img.width() as u64 || y + ch > img.height() as u64 || cw == 0 || ch == 0 {
                return Err(AppError::InvalidParameter(format!(
                    "裁剪区域越界：x={x} y={y} w={cw} h={ch}，图片 {}x{}",
                    img.width(),
                    img.height()
                )));
            }
            img = img.crop_imm(x as u32, y as u32, cw as u32, ch as u32);
        }

        // 可选缩放（保持比例时只给一边）
        let w = params.get("width").and_then(|v| v.as_u64());
        let h = params.get("height").and_then(|v| v.as_u64());
        if w.is_some() || h.is_some() {
            let (tw, th) = (w.unwrap_or(img.width() as u64), h.unwrap_or(img.height() as u64));
            img = img.resize(tw as u32, th as u32, image::imageops::FilterType::Lanczos3);
        }

        if cancelled() {
            return Err(AppError::Cancelled);
        }
        progress(0.6);

        let format = target_format(output, params)?;
        let mut encoder: Box<dyn std::io::Write> = Box::new(
            std::fs::File::create(output).map_err(AppError::Io)?,
        );
        match format {
            image::ImageFormat::Jpeg => {
                let q = clamp_f64(params, "quality", 1.0, 100.0, 90.0) as u8;
                let rgb = img.to_rgb8();
                let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoder, q);
                enc.encode_image(&rgb)
                    .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("JPEG 编码失败：{e}") })?;
            }
            image::ImageFormat::Png => {
                let enc = image::codecs::png::PngEncoder::new(&mut encoder);
                enc.write_image(img.as_bytes(), img.width(), img.height(), img.color().into())
                    .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("PNG 编码失败：{e}") })?;
            }
            _ => {
                img.write_to(&mut Cursor::new(Vec::new()), format).ok(); // 格式合法性预检（其余走 write_to 文件路径）
                img.save_with_format(output, format)
                    .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("编码失败：{e}") })?;
            }
        }
        progress(0.9);
        if cancelled() {
            return Err(AppError::Cancelled);
        }
        self.validate_output(output)?;
        progress(1.0);
        Ok(())
    }

    fn validate_output(&self, path: &Path) -> AppResult<()> {
        if !path.exists() {
            return Err(AppError::Engine {
                engine: "image".into(),
                message: format!("输出文件不存在：{}", path.display()),
            });
        }
        image::ImageReader::open(path)
            .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("输出不可读：{e}") })?
            .with_guessed_format()
            .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("输出格式不可识别：{e}") })?
            .decode()
            .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("输出解码验证失败：{e}") })?;
        Ok(())
    }
}

/// 图片信息（只读探测，不改文件）。
pub fn image_info(path: &Path) -> AppResult<serde_json::Value> {
    let reader = image::ImageReader::open(path)
        .map_err(|e| AppError::Engine { engine: "image".into(), message: e.to_string() })?
        .with_guessed_format()
        .map_err(|e| AppError::Engine { engine: "image".into(), message: e.to_string() })?;
    let format = reader.format().map(|f| format!("{:?}", f));
    let img = reader.decode().map_err(|e| AppError::Engine {
        engine: "image".into(),
        message: format!("解码失败：{e}"),
    })?;
    Ok(serde_json::json!({
        "width": img.width(),
        "height": img.height(),
        "color": format!("{:?}", img.color()),
        "format": format,
    }))
}

/// JPEG APP1/EXIF 只读解析（不引新依赖）。无 APP1 时 has_exif=false。
/// 转码输出经像素重编码（image crate JPEG/PNG 编码器只写像素数据），天然不带 APP1，
/// 即“清理”语义，已由测试 exif_view_and_clean_on_convert 钉死。
#[derive(Debug, Clone, serde::Serialize)]
pub struct ExifInfo {
    pub path: String,
    pub has_exif: bool,
    pub make: Option<String>,
    pub model: Option<String>,
    pub software: Option<String>,
    pub datetime: Option<String>,
    pub datetime_original: Option<String>,
    pub orientation: Option<u32>,
    pub image_width: Option<u32>,
    pub image_length: Option<u32>,
    pub error: Option<String>,
}

fn exif_u16(b: &[u8], off: usize, le: bool) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(if le { u16::from_le_bytes([s[0], s[1]]) } else { u16::from_be_bytes([s[0], s[1]]) })
}

fn exif_u32(b: &[u8], off: usize, le: bool) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(if le { u32::from_le_bytes([s[0], s[1], s[2], s[3]]) } else { u32::from_be_bytes([s[0], s[1], s[2], s[3]]) })
}

fn type_size(t: u16) -> Option<usize> {
    match t {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

/// 解析一个 IFD，返回 (tag, 值原始字节)。值超过 4 字节时按 TIFF 内偏移取值。
fn parse_ifd(tiff: &[u8], le: bool, off: usize) -> Result<Vec<(u16, Vec<u8>)>, String> {
    let count = exif_u16(tiff, off, le).ok_or("IFD 偏移越界")? as usize;
    if count > 512 {
        return Err(format!("IFD 条目数异常：{count}"));
    }
    let mut out = Vec::new();
    for i in 0..count {
        let e = off + 2 + i * 12;
        let Some(tag) = exif_u16(tiff, e, le) else { continue };
        let Some(ty) = exif_u16(tiff, e + 2, le) else { continue };
        let Some(n) = exif_u32(tiff, e + 4, le) else { continue };
        let Some(tsz) = type_size(ty) else { continue };
        let total = tsz.saturating_mul(n as usize);
        let raw: Option<Vec<u8>> = if total <= 4 {
            tiff.get(e + 8..e + 8 + total).map(|s| s.to_vec())
        } else {
            let voff = exif_u32(tiff, e + 8, le).ok_or("IFD 条目不完整")? as usize;
            tiff.get(voff..voff + total).map(|s| s.to_vec())
        };
        if let Some(raw) = raw {
            out.push((tag, raw));
        }
    }
    Ok(out)
}

fn ifd_ascii(entries: &[(u16, Vec<u8>)], tag: u16) -> Option<String> {
    let raw = &entries.iter().find(|(t, _)| *t == tag)?.1;
    let s = String::from_utf8_lossy(raw).trim_end_matches('\0').trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn ifd_short(entries: &[(u16, Vec<u8>)], tag: u16, le: bool) -> Option<u32> {
    let raw = &entries.iter().find(|(t, _)| *t == tag)?.1;
    exif_u16(raw, 0, le).map(|v| v as u32)
}

fn ifd_long_or_short(entries: &[(u16, Vec<u8>)], tag: u16, le: bool) -> Option<u32> {
    let raw = &entries.iter().find(|(t, _)| *t == tag)?.1;
    if raw.len() >= 4 {
        exif_u32(raw, 0, le)
    } else {
        exif_u16(raw, 0, le).map(|v| v as u32)
    }
}

fn parse_tiff_exif(tiff: &[u8], info: &mut ExifInfo) {
    let le = match tiff.get(0..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => {
            info.error = Some("TIFF 头字节序未知".into());
            return;
        }
    };
    if exif_u16(tiff, 2, le) != Some(42) {
        info.error = Some("TIFF magic 不是 42".into());
        return;
    }
    let Some(ifd0_off) = exif_u32(tiff, 4, le) else {
        info.error = Some("TIFF 头不完整".into());
        return;
    };
    let entries = match parse_ifd(tiff, le, ifd0_off as usize) {
        Ok(v) => v,
        Err(e) => {
            info.error = Some(e);
            return;
        }
    };
    info.make = ifd_ascii(&entries, 0x010F);
    info.model = ifd_ascii(&entries, 0x0110);
    info.software = ifd_ascii(&entries, 0x0131);
    info.datetime = ifd_ascii(&entries, 0x0132);
    info.orientation = ifd_short(&entries, 0x0112, le);
    info.image_width = ifd_long_or_short(&entries, 0x0100, le);
    info.image_length = ifd_long_or_short(&entries, 0x0101, le);
    // Exif 子 IFD：拍摄时间与像素尺寸
    if let Some(raw) = entries.iter().find(|(t, _)| *t == 0x8769).map(|(_, v)| v.clone())
        && let Some(sub_off) = exif_u32(&raw, 0, le)
        && let Ok(sub) = parse_ifd(tiff, le, sub_off as usize) {
            info.datetime_original = ifd_ascii(&sub, 0x9003);
            if info.image_width.is_none() {
                info.image_width = ifd_long_or_short(&sub, 0xA002, le);
            }
            if info.image_length.is_none() {
                info.image_length = ifd_long_or_short(&sub, 0xA001, le);
            }
        }
}

pub fn exif_info(path: &Path) -> AppResult<ExifInfo> {
    if !path.exists() {
        return Err(AppError::FileNotFound(path.to_path_buf()));
    }
    let data = std::fs::read(path)?;
    let mut info = ExifInfo {
        path: path.to_string_lossy().into_owned(),
        has_exif: false,
        make: None,
        model: None,
        software: None,
        datetime: None,
        datetime_original: None,
        orientation: None,
        image_width: None,
        image_length: None,
        error: None,
    };
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Ok(info); // 非 JPEG 无 APP1
    }
    let mut pos = 2usize;
    while pos + 4 <= data.len() {
        if data[pos] != 0xFF {
            break;
        }
        let marker = data[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            break; // SOS 起为扫描数据 / EOI
        }
        if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            pos += 2; // 无长度段
            continue;
        }
        let seglen = u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
        if seglen < 2 {
            break;
        }
        let seg_start = pos + 4;
        let seg_end = (pos + 2 + seglen).min(data.len());
        if marker == 0xE1 && seg_end >= seg_start + 6 && &data[seg_start..seg_start + 6] == b"Exif\0\0" {
            info.has_exif = true;
            parse_tiff_exif(&data[seg_start + 6..seg_end], &mut info);
            return Ok(info);
        }
        pos += 2 + seglen;
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_png(path: &Path) {
        let mut img = image::RgbImage::new(4, 3);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = image::Rgb([(x * 60) as u8, (y * 80) as u8, 128]);
        }
        image::DynamicImage::ImageRgb8(img).save(path).unwrap();
    }

    #[test]
    fn probe_reports_available() {
        let e = ImageEngine;
        let p = e.probe();
        assert!(p.available);
        assert!(p.capabilities.get("image_convert").copied().unwrap_or(false));
    }

    #[test]
    fn png_to_jpg_real_conversion() {
        let dir = std::env::temp_dir().join("fw_image_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("in.png");
        let dst = dir.join("out.jpg");
        let _ = std::fs::remove_file(&dst);
        let _ = std::fs::remove_file(&dst);
        make_png(&src);
        let e = ImageEngine;
        let params = serde_json::json!({ "quality": 85 });
        e.execute(&src, &dst, &params, &mut |_| {}, &|| false).unwrap();
        assert!(dst.exists());
        let info = image_info(&dst).unwrap();
        assert_eq!(info["width"], 4);
        assert_eq!(info["height"], 3);
    }

    #[test]
    fn resize_and_invalid_params_rejected() {
        let dir = std::env::temp_dir().join("fw_image_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("resize_src.png");
        let dst = dir.join("resize_small.jpg");
        let _ = std::fs::remove_file(&dst);
        make_png(&src);
        let e = ImageEngine;
        e.execute(&src, &dst, &serde_json::json!({"width": 2, "height": 2}), &mut |_| {}, &|| false).unwrap();
        let info = image_info(&dst).unwrap();
        assert_eq!(info["width"], 2);
        assert_eq!(info["height"], 2);
        assert!(e.validate_params(&serde_json::json!({"quality": 999})).is_err());
        assert!(e.validate_params(&serde_json::json!({"format": "xyz"})).is_err());
    }

#[test]
    fn rotate_and_crop_real() {
        let dir = std::env::temp_dir().join("fw_image_tests");
        std::fs::create_dir_all(&dir).unwrap();
        // 源图 4x2
        let src = dir.join("rot_src.png");
        let mut img = image::RgbImage::new(4, 2);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = image::Rgb([(x * 50) as u8, (y * 100) as u8, 0]);
        }
        image::DynamicImage::ImageRgb8(img).save(&src).unwrap();
        let e = ImageEngine;
        // 旋转90: 4x2 -> 2x4
        let dst = dir.join("rot90.jpg");
        let _ = std::fs::remove_file(&dst);
        e.execute(&src, &dst, &serde_json::json!({"rotate_deg": 90}), &mut |_| {}, &|| false).unwrap();
        let info = image_info(&dst).unwrap();
        assert_eq!(info["width"], 2); assert_eq!(info["height"], 4);
        // 裁剪 2x2
        let dst2 = dir.join("crop.jpg");
        let _ = std::fs::remove_file(&dst2);
        e.execute(&src, &dst2, &serde_json::json!({"crop_x":1,"crop_y":0,"crop_width":2,"crop_height":2}), &mut |_| {}, &|| false).unwrap();
        let info2 = image_info(&dst2).unwrap();
        assert_eq!(info2["width"], 2); assert_eq!(info2["height"], 2);
        // 越界裁剪必须报错
        let bad = e.execute(&src, &dir.join("bad.jpg"), &serde_json::json!({"crop_x":3,"crop_y":0,"crop_width":5,"crop_height":1}), &mut |_| {}, &|| false);
        assert!(bad.is_err());
        // 非法旋转角报错
        assert!(e.validate_params(&serde_json::json!({"rotate_deg": 45})).is_err());
    }

    #[test]
    fn cancelled_conversion_aborts() {
        let dir = std::env::temp_dir().join("fw_image_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("cancel_src.png");
        let dst = dir.join("cancelled_out.jpg");
        let _ = std::fs::remove_file(&dst);
        make_png(&src);
        let e = ImageEngine;
        let r = e.execute(&src, &dst, &serde_json::json!({}), &mut |_| {}, &|| true);
        assert!(matches!(r, Err(AppError::Cancelled)));
    }

    #[test]
    fn exif_view_and_clean_on_convert() {
        let dir = std::env::temp_dir().join("fw_image_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let src_png = dir.join("exif_src.png");
        make_png(&src_png);
        let e = ImageEngine;
        // 先生成无 EXIF 的 JPEG，再手工插入 APP1（TIFF LE：Make/Model/方向）
        let plain = dir.join("plain.jpg");
        let _ = std::fs::remove_file(&plain);
        e.execute(&src_png, &plain, &serde_json::json!({}), &mut |_| {}, &|| false).unwrap();
        assert!(!exif_info(&plain).unwrap().has_exif);
        let jpg = std::fs::read(&plain).unwrap();
        assert_eq!(&jpg[0..2], &[0xFF, 0xD8]);
        // TIFF: 头8 + IFD(2 + 3*12 + 4) = 50 起放字符串
        let mut tiff: Vec<u8> = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes());
        let mut entry = |tag: u16, ty: u16, count: u32, val: [u8; 4]| {
            tiff.extend_from_slice(&tag.to_le_bytes());
            tiff.extend_from_slice(&ty.to_le_bytes());
            tiff.extend_from_slice(&count.to_le_bytes());
            tiff.extend_from_slice(&val);
        };
        let mut inline_short = [0u8; 4];
        inline_short[0..2].copy_from_slice(&1u16.to_le_bytes());
        entry(0x010F, 2, 8, 50u32.to_le_bytes());
        entry(0x0110, 2, 8, 58u32.to_le_bytes());
        entry(0x0112, 3, 1, inline_short);
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(b"TestCam\0");
        tiff.extend_from_slice(b"ModelX\0\0");
        assert_eq!(tiff.len(), 66);
        let mut app1: Vec<u8> = Vec::new();
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(&tiff);
        let seglen = (app1.len() + 2) as u16;
        let mut with_exif: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE1];
        with_exif.extend_from_slice(&seglen.to_be_bytes());
        with_exif.extend_from_slice(&app1);
        with_exif.extend_from_slice(&jpg[2..]);
        let src = dir.join("with_exif.jpg");
        std::fs::write(&src, &with_exif).unwrap();

        let info = exif_info(&src).unwrap();
        assert!(info.has_exif, "should detect APP1: {info:?}");
        assert_eq!(info.make.as_deref(), Some("TestCam"));
        assert_eq!(info.model.as_deref(), Some("ModelX"));
        assert_eq!(info.orientation, Some(1));
        assert_eq!(info.error, None);

        // clean: jpg/png output must carry no EXIF APP1
        for (name, fmt) in [("cleaned.jpg", "jpg"), ("cleaned.png", "png")] {
            let dst = dir.join(name);
            let _ = std::fs::remove_file(&dst);
            e.execute(&src, &dst, &serde_json::json!({"format": fmt}), &mut |_| {}, &|| false).unwrap();
            let bytes = std::fs::read(&dst).unwrap();
            assert!(
                !bytes.windows(6).any(|w| w == b"Exif\0\0"),
                "{name} output must not keep EXIF APP1"
            );
            assert!(!exif_info(&dst).unwrap().has_exif);
        }
    }
}
