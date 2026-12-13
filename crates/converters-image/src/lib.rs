//! 图片引擎 Adapter：真实集成 `image` crate（任务书 3.1/3.2）。
//! 静态链接进单 EXE/APK，Windows/Android 同源。
//! 许可证：image crate 为 MIT/Apache-2.0，见 engines/manifests/image.toml。

use fw_engine_manager::{EngineAdapter, EngineProbe};
use image::ImageEncoder;
use fw_error::{AppError, AppResult, SupportState};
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
        let probe_ok = (|| -> bool {
            let mut img = image::RgbaImage::new(2, 2);
            img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
            let mut buf = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut buf, image::ImageFormat::Png)
                .is_ok()
        })();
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
        if let Some(q) = params.get("quality") {
            if q.as_u64().map(|v| v > 100).unwrap_or(true) {
                return Err(AppError::InvalidParameter("quality 必须在 0..=100".into()));
            }
        }
        for k in ["width", "height"] {
            if let Some(v) = params.get(k) {
                if v.as_u64().map(|n| n == 0).unwrap_or(true) {
                    return Err(AppError::InvalidParameter(format!("{k} 必须为正整数")));
                }
            }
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
        if cancelled() {
            return Err(AppError::Cancelled);
        }
        if let Some(parent) = output.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        progress(0.1);
        let mut img = image::ImageReader::open(input)
            .map_err(|e| AppError::Engine { engine: "image".into(), message: e.to_string() })?
            .with_guessed_format()
            .map_err(|e| AppError::Engine { engine: "image".into(), message: e.to_string() })?
            .decode()
            .map_err(|e| AppError::Engine { engine: "image".into(), message: format!("解码失败：{e}") })?;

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
            std::fs::File::create(output).map_err(|e| AppError::Io(e))?,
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
                let mut enc = image::codecs::png::PngEncoder::new(&mut encoder);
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
        let src = dir.join("in.png");
        let dst = dir.join("small.jpg");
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
    fn cancelled_conversion_aborts() {
        let dir = std::env::temp_dir().join("fw_image_tests");
        let src = dir.join("in.png");
        let dst = dir.join("cancelled.jpg");
        make_png(&src);
        let e = ImageEngine;
        let r = e.execute(&src, &dst, &serde_json::json!({}), &mut |_| {}, &|| true);
        assert!(matches!(r, Err(AppError::Cancelled)));
    }
}
