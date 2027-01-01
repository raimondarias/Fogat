package net.xerohost.fogat.host

import android.content.Intent
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/** All of Fogat: the PCs, the servers of other people and the ones of this phone. */
class MainActivity : TauriActivity() {
  /** What the bars of Android cover of the page, which goes under them. */
  @Volatile
  var covered: Insets = Insets.NONE
    private set

  private var page: WebView? = null

  /** "Back" closes what is open on the page, then goes back in it, and only then leaves. */
  private val back = object : OnBackPressedCallback(true) {
    override fun handleOnBackPressed() {
      val page = page ?: return leave()
      page.evaluateJavascript("!!(window.fogatBack && window.fogatBack())") { done ->
        when {
          done == "true" -> Unit
          page.canGoBack() -> page.goBack()
          else -> leave()
        }
      }
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    Ground.settle(applicationContext)
    Names.follow(applicationContext)
    super.onCreate(savedInstanceState)
    makeRoom(findViewById(android.R.id.content))
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    page = webView
    // The page has its own way to show that there is no more.
    webView.overScrollMode = View.OVER_SCROLL_NEVER
    webView.isVerticalScrollBarEnabled = false
  }

  override fun onResume() {
    super.onResume()
    // The last one added is the first one asked, and Tauri adds its own.
    back.remove()
    onBackPressedDispatcher.addCallback(this, back)
  }

  /** Opened again, with a notice or the QR of a PC. */
  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    page?.evaluateJavascript("window.fogatOpened && window.fogatOpened()", null)
  }

  /** The servers need the app alive. */
  private fun leave() {
    moveTaskToBack(true)
  }

  /** The page ends where the keyboard starts, and never goes under a camera at a side. */
  private fun makeRoom(content: View) {
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      covered = Insets.of(0, bars.top, 0, if (keyboard > 0) 0 else bars.bottom)
      view.setPadding(bars.left, 0, bars.right, keyboard)
      // Already counted: the page must not count them again.
      WindowInsetsCompat.CONSUMED
    }
  }
}
