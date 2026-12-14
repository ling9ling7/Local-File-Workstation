//! 数据格式转换（JSON/XML/CSV/TSV/YAML）：基于 serde 中间值互转。
//! 引擎：serde_json + yaml_serde（官方维护）+ quick-xml(serde) + csv，均为 MIT 系纯 Rust。

use fw_error::{ensure_output_safe, AppError, AppResult};
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataFormat {
    Json,
    Xml,
    Csv,
    Yaml,
}

impl DataFormat {
    pub fn from_ext(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "json" => Some(DataFormat::Json),
            "xml" => Some(DataFormat::Xml),
            "csv" | "tsv" => Some(DataFormat::Csv),
            "yaml" | "yml" => Some(DataFormat::Yaml),
            _ => None,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            DataFormat::Json => "json",
            DataFormat::Xml => "xml",
            DataFormat::Csv => "csv",
            DataFormat::Yaml => "yaml",
        }
    }
}

fn read_text(path: &Path, max_bytes: u64) -> AppResult<String> {
    let size = std::fs::metadata(path)?.len();
    if size > max_bytes {
        return Err(AppError::InvalidParameter(format!(
            "文件过大（{size} 字节，上限 {max_bytes}），数据转换不处理超大文件"
        )));
    }
    let mut s = String::new();
    std::fs::File::open(path)?.read_to_string(&mut s)?;
    Ok(s)
}

/// CSV/TSV → Vec<BTreeMap>（首行表头）。空文件报错，不静默产出空表。
fn csv_to_value(text: &str, delimiter: u8) -> AppResult<serde_json::Value> {
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(text.as_bytes());
    let headers = rdr
        .headers()
        .map_err(|e| AppError::Engine { engine: "data(csv)".into(), message: e.to_string() })?
        .clone();
    if headers.is_empty() {
        return Err(AppError::InvalidParameter("CSV 缺少表头".into()));
    }
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = rec.map_err(|e| AppError::Engine { engine: "data(csv)".into(), message: e.to_string() })?;
        let mut map = serde_json::Map::new();
        for (i, h) in headers.iter().enumerate() {
            let v = rec.get(i).unwrap_or("").trim();
            map.insert(h.to_string(), cell_value(v));
        }
        rows.push(serde_json::Value::Object(map));
    }
    Ok(serde_json::Value::Array(rows))
}

/// CSV 单元格类型推断：数字→数、true/false→布尔、其余字符串（转换可逆性优先，不瞎猜日期）。
fn cell_value(v: &str) -> serde_json::Value {
    if let Ok(i) = v.parse::<i64>() {
        if v.parse::<f64>().map(|_| true).unwrap_or(false) && (v.contains('.') || v.contains('e') || v.contains('E')) {
            // fallthrough to float below
        } else {
            return serde_json::json!(i);
        }
    }
    if let Ok(f) = v.parse::<f64>()
        && v.chars().any(|c| c.is_ascii_digit()) {
            return serde_json::json!(f);
        }
    match v {
        "true" => serde_json::json!(true),
        "false" => serde_json::json!(false),
        _ => serde_json::json!(v),
    }
}

fn value_to_csv(v: &serde_json::Value, delimiter: u8) -> AppResult<String> {
    let rows: Vec<&serde_json::Map<String, serde_json::Value>> = match v {
        serde_json::Value::Array(arr) => arr
            .iter()
            .filter_map(|x| x.as_object())
            .collect::<Vec<_>>()
            .iter().copied()
            .collect(),
        serde_json::Value::Object(_) => vec![v.as_object().unwrap()],
        _ => {
            return Err(AppError::InvalidParameter(
                "转 CSV 需要对象数组或单个对象".into(),
            ))
        }
    };
    if rows.is_empty() {
        return Err(AppError::InvalidParameter("没有可写出的行".into()));
    }
    // 表头为所有行键的并集（按首行顺序，其余追加），避免丢列
    let mut headers: Vec<String> = Vec::new();
    for r in &rows {
        for k in r.keys() {
            if !headers.contains(k) {
                headers.push(k.clone());
            }
        }
    }
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .from_writer(Vec::new());
    wtr.write_record(&headers)
        .map_err(|e| AppError::Engine { engine: "data(csv)".into(), message: e.to_string() })?;
    for r in &rows {
        let rec: Vec<String> = headers
            .iter()
            .map(|h| match r.get(h) {
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(serde_json::Value::Null) => String::new(),
                Some(other) => other.to_string(),
                None => String::new(),
            })
            .collect();
        wtr.write_record(&rec)
            .map_err(|e| AppError::Engine { engine: "data(csv)".into(), message: e.to_string() })?;
    }
    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Engine { engine: "data(csv)".into(), message: e.to_string() })?;
    String::from_utf8(bytes).map_err(|e| AppError::Serialization(e.to_string()))
}

pub fn parse_to_value(text: &str, from: DataFormat, is_tsv: bool) -> AppResult<serde_json::Value> {
    match from {
        DataFormat::Json => serde_json::from_str(text).map_err(|e| AppError::Serialization(e.to_string())),
        DataFormat::Yaml => {
            let v: serde_json::Value = yaml_serde::from_str(text)
                .map_err(|e| AppError::Serialization(format!("YAML 解析失败: {e}")))?;
            Ok(v)
        }
        DataFormat::Xml => {
            let v: serde_json::Value = quick_xml::de::from_str(text)
                .map_err(|e| AppError::Serialization(format!("XML 解析失败: {e}")))?;
            Ok(v)
        }
        DataFormat::Csv => csv_to_value(text, if is_tsv { b'\t' } else { b',' }),
    }
}

pub fn value_to_text(v: &serde_json::Value, to: DataFormat, is_tsv: bool) -> AppResult<String> {
    match to {
        DataFormat::Json => Ok(serde_json::to_string_pretty(v)?),
        DataFormat::Yaml => yaml_serde::to_string(v)
            .map_err(|e| AppError::Serialization(format!("YAML 序列化失败: {e}"))),
        DataFormat::Xml => {
            // 包一层根节点，避免裸值无法成 XML；已有单根对象时直接用其键作根
            let payload = match v {
                serde_json::Value::Object(m) if m.len() == 1 => {
                    let (k, val) = m.iter().next().unwrap();
                    serde_json::json!({ k: val })
                }
                _ => serde_json::json!({ "root": v }),
            };
            quick_xml::se::to_string(&payload)
                .map_err(|e| AppError::Serialization(format!("XML 序列化失败: {e}")))
        }
        DataFormat::Csv => value_to_csv(v, if is_tsv { b'\t' } else { b',' }),
    }
}

/// 数据文件转换：输入路径 → 输出路径（格式按扩展名推断）。
pub fn convert_data_file(input: &Path, output: &Path) -> AppResult<String> {
    convert_data_file_checked(input, output, false)
}

pub fn convert_data_file_checked(input: &Path, output: &Path, allow_overwrite: bool) -> AppResult<String> {
    ensure_output_safe(&[input.to_path_buf()], output, allow_overwrite)?;
    let in_ext = input.extension().and_then(|e| e.to_str()).unwrap_or("");
    let out_ext = output.extension().and_then(|e| e.to_str()).unwrap_or("");
    let from = DataFormat::from_ext(in_ext)
        .ok_or_else(|| AppError::UnsupportedFormat(format!("不支持的输入数据格式: {in_ext}")))?;
    let to = DataFormat::from_ext(out_ext)
        .ok_or_else(|| AppError::UnsupportedFormat(format!("不支持的输出数据格式: {out_ext}")))?;
    let text = read_text(input, 64 * 1024 * 1024)?;
    let value = parse_to_value(&text, from, in_ext.eq_ignore_ascii_case("tsv"))?;
    let out = value_to_text(&value, to, out_ext.eq_ignore_ascii_case("tsv"))?;
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    std::fs::write(output, out)?;
    Ok(format!("{} -> {}", from.name(), to.name()))
}

/// 校验+格式化（不改数据语义）：JSON/YAML/XML 美化，CSV 规范化表头空白。
pub fn validate_and_format(input: &Path, output: &Path) -> AppResult<String> {
    validate_and_format_checked(input, output, false)
}

pub fn validate_and_format_checked(input: &Path, output: &Path, allow_overwrite: bool) -> AppResult<String> {
    ensure_output_safe(&[input.to_path_buf()], output, allow_overwrite)?;
    let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("");
    let fmt = DataFormat::from_ext(ext)
        .ok_or_else(|| AppError::UnsupportedFormat(format!("不支持的格式: {ext}")))?;
    let text = read_text(input, 64 * 1024 * 1024)?;
    let value = parse_to_value(&text, fmt, ext.eq_ignore_ascii_case("tsv"))?;
    let out = value_to_text(&value, fmt, ext.eq_ignore_ascii_case("tsv"))?;
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    std::fs::write(output, out)?;
    Ok(format!("{} 校验通过", fmt.name()))
}

/// 编码检测只读前 8 MiB 样本（大文件不全量进内存），truncated=true 表示未看全。
pub const ENCODING_SAMPLE_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, serde::Serialize)]
pub struct EncodingInfo {
    pub path: String,
    pub size_bytes: u64,
    pub encoding: String,
    pub bom: Option<String>,
    pub valid_utf8: bool,
    pub has_nul: bool,
    pub sample_bytes: usize,
    pub truncated: bool,
    pub note: String,
}

fn classify_encoding(sample: &[u8]) -> (String, Option<String>, bool, String) {
    if sample.is_empty() {
        return ("empty".into(), None, true, "空文件".into());
    }
    // BOM 优先（长前缀在前，避免 FF FE 误判 UTF-32）
    if sample.starts_with(&[0x00, 0x00, 0xFE, 0xFF]) {
        return ("utf-32be".into(), Some("UTF-32BE".into()), false, "BOM 判定".into());
    }
    if sample.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) {
        return ("utf-32le".into(), Some("UTF-32LE".into()), false, "BOM 判定".into());
    }
    if sample.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let ok = std::str::from_utf8(&sample[3..]).is_ok();
        return ("utf-8-bom".into(), Some("UTF-8".into()), ok, "BOM 判定".into());
    }
    if sample.starts_with(&[0xFF, 0xFE]) {
        return ("utf-16le".into(), Some("UTF-16LE".into()), false, "BOM 判定".into());
    }
    if sample.starts_with(&[0xFE, 0xFF]) {
        return ("utf-16be".into(), Some("UTF-16BE".into()), false, "BOM 判定".into());
    }
    // 无 BOM 的 UTF-16 启发式须先于 UTF-8：UTF-16LE 的 ASCII 文本本身也是合法 UTF-8（含 NUL）
    if sample.contains(&0) {
        // 无 BOM 的 UTF-16 启发式：高字节零占比（仅文本样本才成立）
        if sample.len() >= 20 && sample.len() % 2 == 0 {
            let pairs = sample.len() / 2;
            let even_zero = (0..pairs).filter(|&i| sample[i * 2] == 0).count();
            let odd_zero = (0..pairs).filter(|&i| sample[i * 2 + 1] == 0).count();
            let even_ratio = even_zero as f64 / pairs as f64;
            let odd_ratio = odd_zero as f64 / pairs as f64;
            if odd_ratio > 0.4 && even_ratio < 0.1 {
                return ("utf-16le".into(), None, false, "无 BOM，按高字节零占比疑似 UTF-16LE".into());
            }
            if even_ratio > 0.4 && odd_ratio < 0.1 {
                return ("utf-16be".into(), None, false, "无 BOM，按高字节零占比疑似 UTF-16BE".into());
            }
        }
    }
    match std::str::from_utf8(sample) {
        Ok(_) if sample.is_ascii() => {
            ("utf-8".into(), None, true, "纯 ASCII，也是合法 UTF-8".into())
        }
        Ok(_) => ("utf-8".into(), None, true, "严格 UTF-8 校验通过".into()),
        Err(_) => {
            ("non-utf8".into(), None, false,
             "非 UTF-8（疑似 GBK/Windows-936 等编码），不臆测具体编码".into())
        }
    }
}

pub fn detect_encoding(path: &Path) -> AppResult<EncodingInfo> {
    if !path.exists() {
        return Err(AppError::FileNotFound(path.to_path_buf()));
    }
    let size_bytes = std::fs::metadata(path)?.len();
    let mut sample = Vec::new();
    std::fs::File::open(path)?.take(ENCODING_SAMPLE_LIMIT).read_to_end(&mut sample)?;
    let truncated = size_bytes > ENCODING_SAMPLE_LIMIT;
    let has_nul = sample.contains(&0);
    let (encoding, bom, valid_utf8, mut note) = classify_encoding(&sample);
    if truncated {
        note = format!("{note}；仅检测前 {} 字节样本，文件未看全", sample.len());
    }
    Ok(EncodingInfo {
        path: path.to_string_lossy().into_owned(),
        size_bytes,
        encoding,
        bom,
        valid_utf8,
        has_nul,
        sample_bytes: sample.len(),
        truncated,
        note,
    })
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::io::Write;

    fn w(dir: &Path, name: &str, s: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::File::create(&p).unwrap().write_all(s.as_bytes()).unwrap();
        p
    }

    #[test]
    fn json_yaml_csv_roundtrip() {
        let dir = std::env::temp_dir().join("fw_data_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let j = w(&dir, "a.json", r#"{"name":"tom","age":3,"ok":true}"#);
        let y = dir.join("a.yaml");
        let _ = std::fs::remove_file(&y);
        let msg = convert_data_file(&j, &y).unwrap();
        assert!(msg.contains("json -> yaml"));
        let ytext = std::fs::read_to_string(&y).unwrap();
        assert!(ytext.contains("tom"));
        let back = dir.join("back.json");
        let _ = std::fs::remove_file(&back);
        convert_data_file(&y, &back).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&back).unwrap()).unwrap();
        assert_eq!(v["name"], "tom");
        assert_eq!(v["age"], 3);

        // JSON 数组 -> CSV -> JSON
        let arr = w(&dir, "rows.json", r#"[{"a":1,"b":"x"},{"a":2,"b":"y"}]"#);
        let csvp = dir.join("rows.csv");
        let _ = std::fs::remove_file(&csvp);
        convert_data_file(&arr, &csvp).unwrap();
        let csv_text = std::fs::read_to_string(&csvp).unwrap();
        assert!(csv_text.contains("a,b") || csv_text.contains("b,a"), "{csv_text}");
        let back2 = dir.join("rows2.json");
        let _ = std::fs::remove_file(&back2);
        convert_data_file(&csvp, &back2).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&back2).unwrap()).unwrap();
        assert_eq!(v2.as_array().unwrap().len(), 2);
        assert_eq!(v2.as_array().unwrap()[0]["a"], 1);
    }

    #[test]
    fn invalid_json_rejected() {
        let dir = std::env::temp_dir().join("fw_data_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let bad = w(&dir, "bad.json", "{not json");
        assert!(convert_data_file(&bad, &dir.join("x.yaml")).is_err());
        let okfmt = w(&dir, "ok.yaml", "a: 1\nb: two\n");
        let out = dir.join("ok_fmt.yaml");
        let _ = std::fs::remove_file(&out);
        assert!(validate_and_format(&okfmt, &out).unwrap().contains("校验通过"));
        assert!(std::fs::read_to_string(&out).unwrap().contains("a"));
    }

    #[test]
    fn encoding_detection_cases() {
        let dir = std::env::temp_dir().join("fw_data_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, bytes: &[u8]| -> PathBuf {
            let p = dir.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        // 纯 ASCII / UTF-8 中文
        assert_eq!(detect_encoding(&put("enc_ascii.txt", b"hello")).unwrap().encoding, "utf-8");
        let u = detect_encoding(&put("enc_utf8.txt", "hello 你好".as_bytes())).unwrap();
        assert_eq!(u.encoding, "utf-8");
        assert!(u.valid_utf8);
        // UTF-8 BOM
        let b = detect_encoding(&put("enc_bom.txt", &[0xEF, 0xBB, 0xBF, b'a'])).unwrap();
        assert_eq!(b.encoding, "utf-8-bom");
        assert!(b.valid_utf8);
        // UTF-16LE BOM
        let mut le: Vec<u8> = vec![0xFF, 0xFE];
        le.extend("hi".encode_utf16().flat_map(|c| c.to_le_bytes()));
        let l = detect_encoding(&put("enc_u16le.txt", &le)).unwrap();
        assert_eq!(l.encoding, "utf-16le");
        assert!(l.has_nul);
        // UTF-16LE 无 BOM：启发式
        let raw: Vec<u8> = "hello world, this is a test".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        let n = detect_encoding(&put("enc_u16le_raw.txt", &raw)).unwrap();
        assert_eq!(n.encoding, "utf-16le");
        assert!(n.bom.is_none());
        // GBK 字节（你好 = C4 E3 BA C3）不是 UTF-8，只标 non-utf8 不伪报具体编码
        let g = detect_encoding(&put("enc_gbk.txt", &[0xC4, 0xE3, 0xBA, 0xC3])).unwrap();
        assert_eq!(g.encoding, "non-utf8");
        assert!(!g.valid_utf8);
        // 空文件
        assert_eq!(detect_encoding(&put("enc_empty.txt", b"")).unwrap().encoding, "empty");
    }
}
