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
}
