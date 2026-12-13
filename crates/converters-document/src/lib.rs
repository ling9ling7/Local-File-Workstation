//! 文档基础处理：MD↔HTML↔TXT 互转 + DOCX/EPUB 文本提取。
//! 引擎：pulldown-cmark（MD→HTML）、htmd（HTML→MD/纯文本）、zip+quick-xml 读 OOXML/EPUB。
//! DOC/XLS/PPT/ODT 完整转换需 LibreOffice（体积与单 EXE 不兼容），本期只做可真实完成的项并在 UI 标注。

use fw_error::{ensure_output_safe, AppError, AppResult};
use std::io::Read;
use std::path::Path;

fn engine_err(msg: String) -> AppError {
    AppError::Engine { engine: "document".into(), message: msg }
}

fn read_text(path: &Path) -> AppResult<String> {
    std::fs::read_to_string(path).map_err(|e| engine_err(format!("读取失败: {e}")))
}

fn write_text(path: &Path, text: &str) -> AppResult<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    std::fs::write(path, text)?;
    Ok(())
}

/// MD → HTML（完整文档）。CommonMark 基础语法，不跑网络图片等外链。
pub fn md_to_html(input: &Path, output: &Path) -> AppResult<String> {
    let md = read_text(input)?;
    let mut html = String::new();
    let parser = pulldown_cmark::Parser::new(&md);
    pulldown_cmark::html::push_html(&mut html, parser);
    let title = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document".to_string());
    let full = format!(
        "<!DOCTYPE html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\" /><title>{title}</title></head><body>\n{html}\n</body></html>\n"
    );
    write_text(output, &full)?;
    Ok(format!("markdown -> html（{} 字节）", full.len()))
}

/// HTML → MD（htmd）。脚本/样式内容会随标签去除。
pub fn html_to_md(input: &Path, output: &Path) -> AppResult<String> {
    let html = read_text(input)?;
    let md = htmd::convert(&html).map_err(|e| engine_err(format!("HTML 转 MD 失败: {e}")))?;
    write_text(output, &md)?;
    Ok(format!("html -> markdown（{} 字符）", md.chars().count()))
}

/// HTML → 纯文本。
pub fn html_to_txt(input: &Path, output: &Path) -> AppResult<String> {
    let html = read_text(input)?;
    let txt = htmd::convert(&html).map_err(|e| engine_err(format!("HTML 转 TXT 失败: {e}")))?;
    write_text(output, &txt)?;
    Ok(format!("html -> text（{} 字符）", txt.chars().count()))
}

/// MD → TXT（先转 HTML 再取文本，标题层级以纯文本保留）。
pub fn md_to_txt(input: &Path, output: &Path) -> AppResult<String> {
    let dir = output.parent().unwrap_or_else(|| Path::new("."));
    let tmp = dir.join(".fw_md_tmp.html");
    md_to_html(input, &tmp)?;
    let r = html_to_txt(&tmp, output);
    let _ = std::fs::remove_file(&tmp);
    r.map(|_| "markdown -> text".to_string())
}

/// DOCX 文本提取：DOCX 本质是 ZIP，读 word/document.xml 的 w:t 文本节点。
pub fn extract_docx_text(input: &Path, output: &Path) -> AppResult<String> {
    let text = docx_text(input)?;
    write_text(output, &text)?;
    Ok(format!("docx 文本提取（{} 字符）", text.chars().count()))
}

pub fn docx_text(input: &Path) -> AppResult<String> {
    let file = std::fs::File::open(input)?;
    let mut ar = zip::ZipArchive::new(file)
        .map_err(|e| engine_err(format!("DOCX 不是有效 ZIP/OOXML: {e}")))?;
    let mut xml = String::new();
    {
        let mut f = ar
            .by_name("word/document.xml")
            .map_err(|e| engine_err(format!("DOCX 缺少 word/document.xml: {e}")))?;
        f.read_to_string(&mut xml)
            .map_err(|e| engine_err(format!("读取 document.xml 失败: {e}")))?;
    }
    Ok(collect_wt_texts(&xml))
}

/// 段落级提取：按 w:p 分段，段内拼接全部 w:t。
fn collect_wt_texts(xml: &str) -> String {
    use quick_xml::events::Event;
    use quick_xml::Reader;
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut in_text = false;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.name().as_ref() == "w:p" => {
                current.clear();
            }
            Ok(Event::Start(e)) if e.name().as_ref() == "w:t" => {
                in_text = true;
            }
            Ok(Event::Text(t)) if in_text => {
                current.push(quick_xml::escape::unescape(t.as_ref()).map(|c| c.into_owned()).unwrap_or_else(|_| t.as_ref().to_string()));
            }
            Ok(Event::End(e)) if e.name().as_ref() == "w:t" => {
                in_text = false;
            }
            Ok(Event::End(e)) if e.name().as_ref() == "w:p" => {
                paragraphs.push(current.join(""));
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        buf.clear();
    }
    paragraphs.join("\n")
}

/// EPUB 文本提取：按 OPF 清单顺序读 XHTML，去标签拼纯文本。
pub fn extract_epub_text(input: &Path, output: &Path) -> AppResult<String> {
    let file = std::fs::File::open(input)?;
    let mut ar = zip::ZipArchive::new(file)
        .map_err(|e| engine_err(format!("EPUB 不是有效 ZIP: {e}")))?;
    // 找 .opf
    let opf_name = (0..ar.len())
        .find_map(|i| {
            let f = ar.by_index(i).ok()?;
            let n = f.name().ok()?.into_owned();
            if n.ends_with(".opf") { Some(n) } else { None }
        })
        .ok_or_else(|| engine_err("EPUB 缺少 .opf 清单".into()))?;
    let mut opf_xml = String::new();
    ar.by_name(&opf_name)
        .map_err(|e| engine_err(e.to_string()))?
        .read_to_string(&mut opf_xml)
        .map_err(|e| engine_err(e.to_string()))?;

    // spine 顺序的 XHTML（简化：按 manifest 中 xhtml 项顺序；无 spine 时全量）
    let base_dir = Path::new(&opf_name)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let mut spine_ids: Vec<String> = Vec::new();
    let href_by_id = parse_opf_spine(&opf_xml, &mut spine_ids);

    let mut names: Vec<String> = Vec::new();
    if spine_ids.is_empty() {
        for id in href_by_id.keys() {
            names.push(id.clone());
        }
    }
    let mut full = String::new();
    if !spine_ids.is_empty() {
        for id in &spine_ids {
            if let Some(href) = href_by_id.get(id) {
                let joined = if base_dir.as_os_str().is_empty() {
                    href.clone()
                } else {
                    format!("{}/{href}", base_dir.to_string_lossy().replace('\\', "/"))
                };
                if let Ok(mut f) = ar.by_name(&joined) {
                    let mut xhtml = String::new();
                    if f.read_to_string(&mut xhtml).is_ok() {
                        let txt = htmd::convert(&xhtml).unwrap_or_default();
                        full.push_str(&txt);
                        full.push('\n');
                    }
                }
            }
        }
    }
    if full.trim().is_empty() {
        // 兜底：按 ZIP 内 xhtml 顺序全读
        let mut parts = Vec::new();
        for i in 0..ar.len() {
            let mut f = match ar.by_index(i) {
                Ok(f) => f,
                Err(_) => continue,
            };
            let n = f.name().map(|c| c.into_owned()).unwrap_or_default();
            if n.ends_with(".xhtml") || n.ends_with(".html") || n.ends_with(".htm") {
                let mut s = String::new();
                if f.read_to_string(&mut s).is_ok() {
                    parts.push(htmd::convert(&s).unwrap_or_default());
                }
            }
        }
        full = parts.join("\n");
    }
    if full.trim().is_empty() {
        return Err(engine_err("EPUB 未提取到文本（可能为纯图片书）".into()));
    }
    write_text(output, &full)?;
    Ok(format!("epub 文本提取（{} 字符）", full.chars().count()))
}

fn parse_opf_spine(opf: &str, spine_ids: &mut Vec<String>) -> std::collections::HashMap<String, String> {
    use quick_xml::events::Event;
    use quick_xml::Reader;
    let mut map = std::collections::HashMap::new();
    let mut reader = Reader::from_str(opf);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let qname = e.name();
                let local: &str = qname.as_ref();
                let get = |k: &[u8]| -> Option<String> {
                    e.attributes()
                        .filter_map(|a| a.ok())
                        .find(|a| std::str::from_utf8(k).map(|ks| a.key.as_ref() == ks).unwrap_or(false)).map(|a| a.value.into_owned())
                };
                if local == "item" {
                    if let (Some(id), Some(href)) = (get(b"id"), get(b"href")) {
                        map.insert(id, href);
                    }
                } else if local == "itemref"
                    && let Some(idref) = get(b"idref") {
                        spine_ids.push(idref);
                    }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        buf.clear();
    }
    map
}

/// 按扩展名分发文档转换。返回说明字符串。
pub fn convert_document(input: &Path, output: &Path) -> AppResult<String> {
    ensure_output_safe(&[input.to_path_buf()], output, false)?;
    let in_ext = input.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let out_ext = output.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match (in_ext.as_str(), out_ext.as_str()) {
        ("md" | "markdown", "html" | "htm") => md_to_html(input, output),
        ("html" | "htm", "md" | "markdown") => html_to_md(input, output),
        ("html" | "htm", "txt") => html_to_txt(input, output),
        ("md" | "markdown", "txt") => md_to_txt(input, output),
        ("docx", "txt") => extract_docx_text(input, output),
        ("epub", "txt") => extract_epub_text(input, output),
        ("md" | "markdown", "md" | "markdown") | ("html" | "htm", "html" | "htm") => {
            // 同格式：校验可解析后原样复制（不静默假装转换）
            let t = read_text(input)?;
            if in_ext == "md" || in_ext == "markdown" {
                let _ = pulldown_cmark::Parser::new(&t).count();
            } else {
                let _ = htmd::convert(&t).map_err(|e| engine_err(e.to_string()))?;
            }
            write_text(output, &t)?;
            Ok("同格式校验通过，已复制".to_string())
        }
        _ => Err(AppError::UnsupportedFormat(format!(
            "文档转换 {in_ext} -> {out_ext} 本期不支持（DOC/PPT/XLS/ODT 需 LibreOffice，体积不兼容单EXE，见 docs）"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn md_html_txt_roundtrip() {
        let dir = std::env::temp_dir().join("fw_doc_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let md = dir.join("a.md");
        std::fs::File::create(&md).unwrap().write_all(b"# Title\n\nHello **world**.\n").unwrap();
        let html = dir.join("a.html");
        let _ = std::fs::remove_file(&html);
        convert_document(&md, &html).unwrap();
        let h = std::fs::read_to_string(&html).unwrap();
        assert!(h.contains("<h1>") && h.contains("Title"));
        let back = dir.join("b.md");
        let _ = std::fs::remove_file(&back);
        convert_document(&html, &back).unwrap();
        let m = std::fs::read_to_string(&back).unwrap();
        assert!(m.contains("Title") && m.contains("world"), "{m}");
        let txt = dir.join("a.txt");
        let _ = std::fs::remove_file(&txt);
        convert_document(&md, &txt).unwrap();
        assert!(std::fs::read_to_string(&txt).unwrap().contains("Hello"));
    }

    #[test]
    fn docx_and_epub_text_extraction() {
        let dir = std::env::temp_dir().join("fw_doc_tests2");
        std::fs::create_dir_all(&dir).unwrap();
        // 造最小 DOCX
        let docx = dir.join("t.docx");
        {
            let f = std::fs::File::create(&docx).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default();
            zw.start_file("word/document.xml", opts).unwrap();
            zw.write_all(br#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body><w:p><w:r><w:t>Hello DOCX</w:t></w:r></w:p><w:p><w:r><w:t>Second para</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
            zw.finish().unwrap();
        }
        let out = dir.join("t.txt");
        let _ = std::fs::remove_file(&out);
        convert_document(&docx, &out).unwrap();
        let t = std::fs::read_to_string(&out).unwrap();
        assert!(t.contains("Hello DOCX") && t.contains("Second para"), "{t}");

        // 造最小 EPUB
        let epub = dir.join("t.epub");
        {
            let f = std::fs::File::create(&epub).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default();
            zw.start_file("mimetype", opts).unwrap();
            zw.write_all(b"application/epub+zip").unwrap();
            zw.start_file("OEBPS/content.opf", opts).unwrap();
            zw.write_all(br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#).unwrap();
            zw.start_file("OEBPS/c1.xhtml", opts).unwrap();
            zw.write_all(b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>EPUB body text</p></body></html>").unwrap();
            zw.finish().unwrap();
        }
        let out2 = dir.join("e.txt");
        let _ = std::fs::remove_file(&out2);
        convert_document(&epub, &out2).unwrap();
        assert!(std::fs::read_to_string(&out2).unwrap().contains("EPUB body text"));
    }

    #[test]
    fn unsupported_doc_rejected() {
        let dir = std::env::temp_dir().join("fw_doc_tests");
        let f = dir.join("x.doc");
        assert!(convert_document(&f, &dir.join("x.txt")).is_err());
    }
}
