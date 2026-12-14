package com.fileworkstation.app

import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // 边到边模式下 WebView 会画到状态栏/导航栏下面。
    // 读取系统栏真实 inset，给窗口根视图加 padding 并注入 CSS 变量
    // --sat/--sab(px)，前端据此给顶部与底部留位，避免按钮被遮挡
    // （不能只靠 env(safe-area-*)：部分 WebView 不下发该变量）。
    applySystemBarInsets(window.decorView)
  }

  private fun applySystemBarInsets(root: View) {
    ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars())
      val topPx = bars.top
      val bottomPx = bars.bottom
      // 1) 物理留位：根视图内边距（WebView 容器随之收缩）
      view.setPadding(view.paddingLeft, topPx, view.paddingRight, bottomPx)
      // 2) 变量注入：前端 --sat/--sab 与 env() 取大后用于留位
      val density = resources.displayMetrics.density
      val topCss = (topPx / density).toInt().coerceAtLeast(0)
      val bottomCss = (bottomPx / density).toInt().coerceAtLeast(0)
      view.post {
        try {
          val js = "document.documentElement.style.setProperty('--sat','" + topCss + "px');" +
            "document.documentElement.style.setProperty('--sab','" + bottomCss + "px');"
          findWebView(view)?.evaluateJavascript(js, null)
        } catch (_: Exception) {
          // 注入失败时前端还有 env() 兜底与默认留位
        }
      }
      insets
    }
    ViewCompat.requestApplyInsets(root)
  }

  private fun findWebView(root: View): WebView? {
    if (root is WebView) return root
    if (root is android.view.ViewGroup) {
      for (i in 0 until root.childCount) {
        val found = findWebView(root.getChildAt(i))
        if (found != null) return found
      }
    }
    return null
  }
}
