//! PDF 基础处理（lopdf，MIT）：信息、合并、按页提取/拆分、删页。
//! 许可证：lopdf 为 MIT，见 engines/manifests/pdf.toml。纯 Rust 静态链接，无外置二进制。

use fw_error::{ensure_output_safe, AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfInfo {
    pub path: String,
    pub pages: usize,
    pub version: String,
    pub title: Option<String>,
    pub author: Option<String>,
}

fn load(path: &Path) -> AppResult<lopdf::Document> {
    if !path.exists() {
        return Err(AppError::FileNotFound(path.to_path_buf()));
    }
    lopdf::Document::load(path).map_err(|e| AppError::Engine {
        engine: "pdf(lopdf)".into(),
        message: format!("PDF 加载失败：{e}"),
    })
}

fn save(doc: &mut lopdf::Document, path: &Path) -> AppResult<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    doc.save(path).map(|_| ()).map_err(|e| AppError::Engine {
        engine: "pdf(lopdf)".into(),
        message: format!("PDF 保存失败：{e}"),
    })
}

pub fn pdf_info(path: &Path) -> AppResult<PdfInfo> {
    let doc = load(path)?;
    let pages = doc.get_pages().len();
    let version = doc.version.to_string();
    let meta = |key: &[u8]| -> Option<String> {
        doc.trailer
            .get(b"Info")
            .ok()
            .and_then(|info| doc.get_object(info.as_reference().ok()?).ok())
            .and_then(|o| o.as_dict().ok())
            .and_then(|d| d.get(key).ok())
            .and_then(|o| o.as_str().ok())
            .map(|s| String::from_utf8_lossy(s).into_owned())
    };
    Ok(PdfInfo {
        path: path.to_string_lossy().into_owned(),
        pages,
        version,
        title: meta(b"Title"),
        author: meta(b"Author"),
    })
}

/// 合并多个 PDF（按输入顺序）。实现参考 lopdf 官方 merge 示例：
/// 先把每页的继承属性（MediaBox/CropBox/Resources/Rotate）物化，再重编号收集对象。
pub fn merge_pdfs(inputs: &[PathBuf], output: &Path) -> AppResult<usize> {
    use lopdf::{Bookmark, Dictionary, Document, Object, ObjectId};

    fn inherited(
        doc: &Document,
        page_id: ObjectId,
        key: &[u8],
    ) -> Option<Object> {
        let mut current = page_id;
        let mut visited = HashSet::new();
        loop {
            if !visited.insert(current) {
                return None;
            }
            let node = doc.get_dictionary(current).ok()?;
            if let Ok(value) = node.get(key) {
                match doc.dereference(value) {
                    Ok((_, Object::Null)) | Err(_) => {}
                    Ok(_) => return Some(value.clone()),
                }
            }
            match node.get(b"Parent") {
                Err(_) | Ok(Object::Null) => return None,
                Ok(parent) => current = parent.as_reference().ok()?,
            }
        }
    }

    fn materialize(doc: &Document, page_id: ObjectId) -> AppResult<Dictionary> {
        let mut page = doc
            .get_dictionary(page_id)
            .map_err(|e| AppError::Engine {
                engine: "pdf(lopdf)".into(),
                message: format!("读取页面失败：{e}"),
            })?
            .clone();
        if let Some(mb) = inherited(doc, page_id, b"MediaBox") {
            page.set("MediaBox", mb.clone());
            let cb = inherited(doc, page_id, b"CropBox").unwrap_or(mb);
            page.set("CropBox", cb);
        }
        if let Some(res) = inherited(doc, page_id, b"Resources") {
            page.set("Resources", res);
        }
        let rot = inherited(doc, page_id, b"Rotate").unwrap_or(Object::Integer(0));
        page.set("Rotate", rot);
        Ok(page)
    }

    if inputs.is_empty() {
        return Err(AppError::InvalidParameter("合并至少需要 1 个 PDF".into()));
    }
    ensure_output_safe(inputs, output, false)?;

    let mut document = Document::with_version("1.5");
    let mut max_id: u32 = 1;
    let mut documents_pages: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut documents_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut pagenum = 1u32;
    let mut total_pages = 0usize;

    for input in inputs {
        let mut doc = load(input)?;
        for page_id in doc.get_pages().into_values() {
            let page = materialize(&doc, page_id)?;
            doc.objects.insert(page_id, Object::Dictionary(page));
        }
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        for object_id in doc.get_pages().into_values() {
            document.add_bookmark(
                Bookmark::new(
                    format!("Page {}", pagenum),
                    [0.0, 0.0, 0.0],
                    0,
                    object_id,
                ),
                None,
            );
            pagenum += 1;
            total_pages += 1;
            let obj = doc.get_object(object_id).map_err(|e| AppError::Engine {
                engine: "pdf(lopdf)".into(),
                message: e.to_string(),
            })?;
            documents_pages.insert(object_id, obj.clone());
        }
        documents_objects.extend(doc.objects);
    }

    // 收集 Catalog/Pages 骨架，其余对象全部并入
    let mut catalog_object: Option<(ObjectId, Object)> = None;
    let mut pages_object: Option<(ObjectId, Object)> = None;
    for (object_id, object) in documents_objects {
        match object.type_name().unwrap_or(b"") {
            b"Catalog" => {
                if catalog_object.is_none() {
                    catalog_object = Some((object_id, object));
                }
            }
            b"Pages" => {
                if let Ok(dict) = object.as_dict()
                    && pages_object.is_none() {
                        pages_object = Some((object_id, Object::Dictionary(dict.clone())));
                    }
            }
            _ => {
                document.objects.insert(object_id, object);
            }
        }
    }

    let (_old_pages_id, mut pages) = match pages_object {
        Some((id, Object::Dictionary(d))) => (id, d),
        _ => return Err(AppError::Engine {
            engine: "pdf(lopdf)".into(),
            message: "输入 PDF 缺少 Pages 节点，无法合并".into(),
        }),
    };
    let (_, mut catalog) = match catalog_object {
        Some((id, Object::Dictionary(d))) => (id, d),
        _ => return Err(AppError::Engine {
            engine: "pdf(lopdf)".into(),
            message: "输入 PDF 缺少 Catalog，无法合并".into(),
        }),
    };

    // 用新文档（Document::with_version）自带的对象分配器新建 Pages/Catalog，
    // 避免与 lopdf save() 写出的 xref 流对象编号撞车（实测旧 Pages=(1,0) 时出现两个 1 0 obj）。
    let pages_id = document.new_object_id();
    let kids: Vec<Object> = documents_pages.keys().map(|id| (*id).into()).collect();
    pages.set("Kids", Object::Array(kids));
    pages.set("Count", total_pages as i64);
    pages.set("Type", Object::Name(b"Pages".to_vec()));

    for (id, obj) in documents_pages {
        let mut dict = match obj {
            Object::Dictionary(d) => d,
            other => {
                document.objects.insert(id, other);
                continue;
            }
        };
        dict.set("Parent", pages_id);
        document.objects.insert(id, Object::Dictionary(dict));
    }
    document.objects.insert(pages_id, Object::Dictionary(pages));

    let catalog_id = document.new_object_id();
    catalog.set("Pages", pages_id);
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    document.objects.insert(catalog_id, Object::Dictionary(catalog));
    document.trailer.set("Root", catalog_id);
    save(&mut document, output)?;
    Ok(total_pages)
}

/// 提取指定页（一行一个 PDF）：pages 为 1 起页码列表，为空=全部。
pub fn extract_pages(input: &Path, output: &Path, pages: &[u32]) -> AppResult<usize> {
    ensure_output_safe(&[input.to_path_buf()], output, false)?;
    let mut doc = load(input)?;
    let all: Vec<u32> = doc.get_pages().into_keys().collect(); // BTreeMap 已按页码排序
    let keep: Vec<u32> = if pages.is_empty() {
        all.clone()
    } else {
        pages.to_vec()
    };
    for p in &keep {
        if !all.contains(p) {
            return Err(AppError::InvalidParameter(format!(
                "页码 {p} 不存在（共 {} 页）",
                all.len()
            )));
        }
    }
    let to_delete: Vec<u32> = all.iter().copied().filter(|p| !keep.contains(p)).collect();
    if !to_delete.is_empty() {
        doc.delete_pages(&to_delete); // 必须一次性删：逐个删时页码会重排错位
    }
    let n = doc.get_pages().len();
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    doc.save(output).map_err(|e| AppError::Engine {
        engine: "pdf(lopdf)".into(),
        message: format!("保存失败：{e}"),
    })?;
    Ok(n)
}

/// 拆分：把每一页拆成单独 PDF，返回生成的文件路径列表。
pub fn split_pages(input: &Path, out_dir: &Path) -> AppResult<Vec<PathBuf>> {
    let doc = load(input)?;
    let page_nums: Vec<u32> = doc.get_pages().into_keys().collect();
    std::fs::create_dir_all(out_dir)?;
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "page".to_string());
    let mut out = Vec::new();
    for p in page_nums {
        let dest = out_dir.join(format!("{stem}_p{p}.pdf"));
        ensure_output_safe(&[input.to_path_buf()], &dest, false)?;
        extract_pages(input, &dest, &[p])?;
        out.push(dest);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    fn make_pdf(path: &Path, pages: u32) {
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
    fn info_merge_extract_split() {
        let dir = std::env::temp_dir().join("fw_pdf_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.pdf");
        let b = dir.join("b.pdf");
        make_pdf(&a, 2);
        make_pdf(&b, 1);

        let info = pdf_info(&a).unwrap();
        assert_eq!(info.pages, 2);

        let merged = dir.join("merged.pdf");
        let _ = std::fs::remove_file(&merged);
        let n = merge_pdfs(&[a.clone(), b.clone()], &merged).unwrap();
        assert_eq!(n, 3);
        assert_eq!(pdf_info(&merged).unwrap().pages, 3);

        let one = dir.join("one.pdf");
        let _ = std::fs::remove_file(&one);
        let n1 = extract_pages(&merged, &one, &[2]).unwrap();
        assert_eq!(n1, 1);
        assert_eq!(pdf_info(&one).unwrap().pages, 1);

        let bad = extract_pages(&merged, &dir.join("bad.pdf"), &[99]);
        assert!(bad.is_err());

        let outdir = dir.join("split");
        let _ = std::fs::remove_dir_all(&outdir);
        let files = split_pages(&merged, &outdir).unwrap();
        assert_eq!(files.len(), 3);
        assert!(files.iter().all(|f| f.exists()));
    }
}
