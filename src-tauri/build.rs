fn main() {
    // 发布构建前若生成了 ffmpeg 瘦身包，则让 ffmpeg_bundle.rs 能 include 到；
    // 未生成（开发构建）时生成空占位常量，业务走 engines/windows 开发定位。
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let gen_path = std::path::Path::new(&out_dir).join("ffmpeg_bundle_gen.rs");
    let zip_path = std::path::Path::new("resources/ffmpeg-minimal.zip");
    let sha_path = std::path::Path::new("resources/ffmpeg-bundle.sha256");
    let is_windows_target = std::env::var("CARGO_CFG_TARGET_OS").map(|v| v == "windows").unwrap_or(false);
    let content = if is_windows_target && zip_path.exists() {
        let sha = std::fs::read_to_string(sha_path).unwrap_or_default();
        let abs = zip_path
            .canonicalize()
            .unwrap_or_else(|_| zip_path.to_path_buf())
            .to_string_lossy()
            .replace('\\', "/");
        // 用 {: ?} 输出 Rust 字符串字面量（含转义），避免路径里的 \f 等被当转义符
        format!(
            "pub const BUNDLED_ZIP: Option<&[u8]> = Some(include_bytes!({abs:?}));\npub const EXPECTED_ZIP_SHA256: Option<&str> = Some({sha:?});\n",
            sha = sha.trim()
        )
    } else {
        "pub const BUNDLED_ZIP: Option<&[u8]> = None;\npub const EXPECTED_ZIP_SHA256: Option<&str> = None;\n".to_string()
    };
    std::fs::write(&gen_path, content).expect("write ffmpeg bundle gen");
    println!("cargo:rerun-if-changed=resources/ffmpeg-minimal.zip");
    println!("cargo:rerun-if-changed=resources/ffmpeg-bundle.sha256");
    tauri_build::build()
}
