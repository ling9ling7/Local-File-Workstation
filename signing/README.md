# 签名说明

- `release.keystore`：本地发布密钥（alias=fileworkstation），**不入 git**（含私钥）。
- 换机发布前按 scripts/sign-android.ps1 重新生成并妥善备份（丢失=无法更新安装）。
- Tauri Android 构建产物为 unsigned；发布前用 apksigner 签名（v2/v3），AAB 由应用商店签名。
