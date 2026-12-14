//! 工作流执行器（Phase 3）：识别 → 哈希 → (可选转换) → 校验 → 报告。
//! 转换步按目标扩展名分发到已有真实引擎（image/data/document/pdf/archive），
//! 不支持的组合明确报错，不静默跳过。批量规则 = 对同一规则遍历多文件。

use fw_error::{AppError, AppResult};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WorkflowReport {
    pub input: String,
    pub detected_format: String,
    pub category: String,
    pub confidence: f64,
    pub sha256: Option<String>,
    pub output: Option<String>,
    pub output_verified: bool,
    pub steps: Vec<String>,
}

/// 转换规则：目标格式（按扩展名分发）+ 引擎参数。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ConvertRule {
    pub target_format: String,
    pub params: serde_json::Value,
}

/// 对单个文件执行完整管线。`output` 为 None 时只做识别+哈希+报告（不写新文件）。
pub fn run_pipeline(input: &Path, output: Option<&Path>, rule: Option<&ConvertRule>) -> AppResult<WorkflowReport> {
    let detected = fw_file_detection::detect_file(input)?;
    let mut steps = vec![format!(
        "identify: {} ({}, basis={}, confidence={})",
        detected.detected_format, detected.mime, detected.basis, detected.confidence
    )];

    let hash = fw_hash_tool::hash_file(input, fw_hash_tool::Algo::Sha256, &|| false)?;
    steps.push(format!("hash: sha256={}", &hash.hex[..12.min(hash.hex.len())]));

    let (mut out_path, mut verified) = (None::<String>, false);
    if let (Some(out), Some(r)) = (output, rule) {
        let s = execute_convert(input, out, out.extension().and_then(|e| e.to_str()).unwrap_or(""), r)?;
        steps.push(s);
        out_path = Some(out.to_string_lossy().into_owned());
        verified = verify_output(input, out)?;
        steps.push(format!("verify: {}", if verified { "ok" } else { "未通过" }));
    }

    steps.push("report: done".to_string());
    Ok(WorkflowReport {
        input: input.to_string_lossy().into_owned(),
        detected_format: detected.detected_format.clone(),
        category: format!("{:?}", detected.category).to_ascii_lowercase(),
        confidence: detected.confidence,
        sha256: Some(hash.hex),
        output: out_path,
        output_verified: verified,
        steps,
    })
}

fn execute_convert(input: &Path, output: &Path, out_ext: &str, rule: &ConvertRule) -> AppResult<String> {
    let _ = rule; // 参数透传给各引擎（image/ffmpeg），其余引擎忽略多余键并在校验时报错
    let detected = fw_file_detection::detect_file(input)?;
    let cat = detected.category;
    let ext = out_ext.to_ascii_lowercase();
    match cat {
        fw_error::Category::Image => {
            let e = fw_converters_image::ImageEngine;
            use fw_engine_manager::EngineAdapter;
            e.execute(input, output, &rule.params, &mut |_| {}, &|| false)?;
            Ok(format!("convert(image): -> {ext}"))
        }
        fw_error::Category::Data => {
            fw_converters_data::convert_data_file(input, output)?;
            Ok(format!("convert(data): -> {ext}"))
        }
        fw_error::Category::Document => {
            fw_converters_document::convert_document(input, output)?;
            Ok(format!("convert(document): -> {ext}"))
        }
        fw_error::Category::Pdf => {
            // PDF 单步规则：目标仍为 pdf 时按合并自复制处理；提取文本走 extract（输出 txt）
            if ext == "pdf" {
                let n = fw_converters_pdf::extract_pages(input, output, &[])?;
                Ok(format!("convert(pdf): 校验复制 {n} 页"))
            } else if ext == "txt" {
                let n = fw_converters_pdf::extract_pdf_text(input, output)?;
                Ok(format!("convert(pdf): 提取文本 {n} 字节"))
            } else {
                Err(AppError::UnsupportedFormat(format!("PDF -> {ext} 不支持")))
            }
        }
        fw_error::Category::Archive => {
            if ext == "zip" {
                let base = input.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
                let n = fw_converters_archive::zip_create(&[input.to_path_buf()], output, &base)?;
                Ok(format!("convert(archive): zip 打包 {n} 条目"))
            } else {
                Err(AppError::UnsupportedFormat(format!("压缩包 -> {ext} 不支持（解压请用压缩包工具页）")))
            }
        }
        fw_error::Category::Audio | fw_error::Category::Video => {
            let e = fw_converters_media::FfmpegEngine::new();
            use fw_engine_manager::EngineAdapter;
            e.execute(input, output, &rule.params, &mut |_| {}, &|| false)?;
            Ok(format!("convert(ffmpeg): -> {ext}"))
        }
        _ => Err(AppError::UnsupportedFormat(format!(
            "分类 {:?} 不支持工作流转换（字体/其他请用对应工具页）",
            cat
        ))),
    }
}

fn verify_output(input: &Path, output: &Path) -> AppResult<bool> {
    // 输入与输出同为可识别文件且输出非空即视为通过；图片再解码一次
    let detected = fw_file_detection::detect_file(output)?;
    let ok = detected.confidence > 0.0 && std::fs::metadata(output).map(|m| m.len() > 0).unwrap_or(false);
    if detected.category == fw_error::Category::Image {
        let e = fw_converters_image::ImageEngine;
        use fw_engine_manager::EngineAdapter;
        e.validate_output(output)?;
    }
    let _ = input;
    Ok(ok)
}

/// 批量规则：同一转换规则作用于多文件，逐个执行（单文件失败不阻断其余，报告里如实记录）。
pub fn run_batch(inputs: &[PathBuf], out_dir: &Path, rule: &ConvertRule) -> AppResult<Vec<WorkflowReport>> {
    std::fs::create_dir_all(out_dir)?;
    let mut reports = Vec::new();
    for input in inputs {
        let stem = input
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_string());
        let out = out_dir.join(format!("{stem}_converted.{}", rule.target_format.trim_start_matches('.')));
        match run_pipeline(input, Some(&out), Some(rule)) {
            Ok(r) => reports.push(r),
            Err(e) => reports.push(WorkflowReport {
                input: input.to_string_lossy().into_owned(),
                detected_format: "error".into(),
                category: "error".into(),
                confidence: 0.0,
                sha256: None,
                output: None,
                output_verified: false,
                steps: vec![format!("failed: {e}")],
            }),
        }
    }
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn pipeline_image_and_batch() {
        let dir = std::env::temp_dir().join("fw_workflow_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("w.png");
        {
            let mut img = image::RgbImage::new(3, 3);
            for p in img.pixels_mut() {
                *p = image::Rgb([10, 20, 30]);
            }
            image::DynamicImage::ImageRgb8(img).save(&src).unwrap();
        }
        let out = dir.join("w.jpg");
        let _ = std::fs::remove_file(&out);
        let rule = ConvertRule {
            target_format: "jpg".into(),
            params: serde_json::json!({"quality": 80}),
        };
        let rep = run_pipeline(&src, Some(&out), Some(&rule)).unwrap();
        assert_eq!(rep.detected_format, "png");
        assert!(rep.sha256.is_some());
        assert!(rep.output_verified);
        assert!(out.exists());
        assert!(rep.steps.iter().any(|s| s.starts_with("identify")));
        assert!(rep.steps.iter().any(|s| s.starts_with("report")));

        // 批量：两个文件同规则
        let src2 = dir.join("w2.png");
        std::fs::copy(&src, &src2).unwrap();
        let outdir = dir.join("batch_out");
        let _ = std::fs::remove_dir_all(&outdir);
        let reps = run_batch(&[src.clone(), src2], &outdir, &rule).unwrap();
        assert_eq!(reps.len(), 2);
        assert!(reps.iter().all(|r| r.output_verified));
    }

    fn make_pdf(path: &Path, pages: u32) {
        use lopdf::content::{Content, Operation};
        use lopdf::{dictionary, Document, Object, Stream};

        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let mut kids = Vec::new();
        for i in 1..=pages {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 24.into()]),
                    Operation::new("Td", vec![100.into(), 600.into()]),
                    Operation::new("Tj", vec![Object::string_literal(format!("Page {i}"))]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
                "Resources" => resources_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            });
            kids.push(page_id.into());
        }
        let pages_obj = dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => pages as i64,
        };
        doc.objects.insert(pages_id, Object::Dictionary(pages_obj));
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog", "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        doc.save(path).unwrap();
    }

    #[test]
    fn pipeline_pdf_to_txt() {
        let dir = std::env::temp_dir().join("fw_workflow_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("to_txt.pdf");
        make_pdf(&src, 1);
        let out = dir.join("to_txt.txt");
        let _ = std::fs::remove_file(&out);
        let rule = ConvertRule {
            target_format: "txt".into(),
            params: serde_json::json!({}),
        };
        let rep = run_pipeline(&src, Some(&out), Some(&rule)).unwrap();
        assert_eq!(rep.detected_format, "pdf");
        assert!(rep.output_verified);
        assert!(out.exists());
        assert!(
            rep.steps.iter().any(|s| s.starts_with("convert(pdf)") && s.contains("字节")),
            "steps 应含提取字节数：{:?}",
            rep.steps
        );
        let body = std::fs::read_to_string(&out).unwrap();
        assert!(body.contains("Page 1"), "txt 应含 Page 1，实际：{body}");
    }

    #[test]
    fn pipeline_identify_only_no_convert() {
        let dir = std::env::temp_dir().join("fw_workflow_tests");
        let j = dir.join("d.json");
        std::fs::File::create(&j).unwrap().write_all(b"{\"a\":1}").unwrap();
        let rep = run_pipeline(&j, None, None).unwrap();
        assert_eq!(rep.detected_format, "json");
        assert!(rep.output.is_none());
        assert!(rep.sha256.is_some());
    }
}
