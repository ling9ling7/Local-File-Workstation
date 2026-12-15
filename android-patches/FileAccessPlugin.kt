package com.fileworkstation.app

import android.app.Activity
import android.net.Uri
import android.os.Environment
import android.provider.OpenableColumns
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

/**
 * SAF 文件写回桥（Phase 5 P1-1）。
 *
 * 背景（实测 tauri-plugin-dialog 2.9 源码）：
 * - 打开文件：ACTION_GET_CONTENT，插件内部 getPathFromUri 转真实路径回 JS，Rust 可直读。
 * - 保存文件：ACTION_CREATE_DOCUMENT，回调只回 content:// URI 字符串。
 * 因此保存场景必须由 Kotlin 把 Rust 写出的临时文件流式拷回目标 URI，
 * 绝不能把 content:// 当普通路径喂给 Rust（任务书 5.2）。
 */
@InvokeArg
class CopyToUriArgs {
    lateinit var localPath: String
    lateinit var uri: String
}

@TauriPlugin
class FileAccessPlugin(private val activity: Activity) : Plugin(activity) {

    @Command
    fun copyToUri(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(CopyToUriArgs::class.java)
            val src = File(args.localPath)
            if (!src.exists()) {
                invoke.reject("本地临时文件不存在：${args.localPath}")
                return
            }
            val target = Uri.parse(args.uri)
            val resolver = activity.contentResolver
            resolver.openOutputStream(target, "wt")?.use { out ->
                src.inputStream().use { input ->
                    input.copyTo(out)
                }
            } ?: run {
                invoke.reject("无法打开目标 URI 写入流：${args.uri}")
                return
            }
            val result = JSObject()
            result.put("bytes", src.length())
            invoke.resolve(result)
        } catch (e: Exception) {
            invoke.reject("拷贝回 URI 失败：${e.message}")
        }
    }

    @Command
    fun uriToTemp(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(CopyToUriArgs::class.java)
            val uri = Uri.parse(args.uri)
            // 临时名带原名主体（fw_in_<时间戳>_<原名>）：后端按扩展名+签名识别类型，
            // 前端从该名剥前缀即可显示/命名原文件；查不到原名时回退 .tmp。
            var tmpName: String? = null
            try {
                activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) {
                        val raw = c.getString(0) ?: ""
                        val clean = raw.map { ch ->
                            if (ch.isLetterOrDigit() || ch == '.' || ch == '_' || ch == '-' || ch.code > 127) ch else '_'
                        }.joinToString("").trim('.', '_').take(80)
                        if (clean.isNotEmpty()) {
                            val dot = clean.lastIndexOf('.')
                            val extOk = dot > 0 && clean.substring(dot + 1).length in 1..8 &&
                                clean.substring(dot + 1).all { it.isLetterOrDigit() }
                            tmpName = System.currentTimeMillis().toString() + "_" + if (extOk) clean else "$clean.tmp"
                        }
                    }
                }
            } catch (_: Exception) { }
            val tmp = if (tmpName != null) File(activity.cacheDir, "fw_in_$tmpName") else File.createTempFile("fw_in_", ".tmp", activity.cacheDir)
            if (tmp.exists()) tmp.delete()
            activity.contentResolver.openInputStream(uri)?.use { input ->
                tmp.outputStream().use { out -> input.copyTo(out) }
            } ?: run {
                invoke.reject("无法打开源 URI 读取流：${args.uri}")
                return
            }
            val result = JSObject()
            result.put("path", tmp.absolutePath)
            result.put("bytes", tmp.length())
            invoke.resolve(result)
        } catch (e: Exception) {
            invoke.reject("URI 拷到临时文件失败：${e.message}")
        }
    }

    // Android 无目录选择器：批量输出固定到 app 专属外部 Pictures 目录（免权限、相册可见）
    @Command
    fun externalPicturesPath(invoke: Invoke) {
        try {
            val dir = activity.getExternalFilesDir(Environment.DIRECTORY_PICTURES)
                ?: activity.getExternalFilesDir(null)
            if (dir == null) {
                invoke.reject("无法获取外部存储目录")
                return
            }
            if (!dir.exists()) dir.mkdirs()
            val result = JSObject()
            result.put("path", dir.absolutePath)
            invoke.resolve(result)
        } catch (e: Exception) {
            invoke.reject("获取默认输出目录失败：${e.message}")
        }
    }
}
