package net.xerohost.fogat.host

import android.Manifest
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.view.View
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  /** What the bars of Android cover of the page, which goes under them. */
  @Volatile
  var covered: Insets = Insets.NONE
    private set

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    // "Back" on the first page leaves the app, but the servers need it alive. Before
    // everything else, so that it is the last one asked.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        moveTaskToBack(true)
      }
    })
    super.onCreate(savedInstanceState)
    makeRoom(findViewById(android.R.id.content))
    // The notice of the servers that are on. Android asks once or twice, never more.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && savedInstanceState == null) {
      requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
    }
  }

  /** Opened again from the panel, with what it says now. */
  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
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
