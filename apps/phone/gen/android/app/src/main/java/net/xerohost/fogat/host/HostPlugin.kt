package net.xerohost.fogat.host

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.browser.customtabs.CustomTabColorSchemeParams
import androidx.browser.customtabs.CustomTabsIntent
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import app.tauri.plugin.PluginManager

@InvokeArg
class BrowseArgs {
  lateinit var to: String
}

@InvokeArg
class ShareArgs {
  lateinit var text: String
}

@InvokeArg
class NoticeArgs {
  lateinit var room: String
  var key: String? = null
}

@InvokeArg
class TextArgs {
  lateinit var texts: String
}

/** What only Android can do for Fogat. The page has no permission to call it. */
@TauriPlugin
class HostPlugin(private val first: Activity) : Plugin(first) {
  private var asked = false

  /** The one on screen now: the first one ends when the person closes it. */
  private val activity: Activity get() = PluginManager.activity ?: first

  /**
   * A server has just been turned on. Its notice is what says it, and without
   * leave to use the battery Android closes it after a while: both are asked
   * for here once, and after that the app shows what is missing.
   */
  @Command
  fun askToGoOn(invoke: Invoke) = attempt(invoke) {
    if (!asked) activity.runOnUiThread { askToNotify { askBatteryOnce() } }
    asked = true
    JSObject()
  }

  private fun askBatteryOnce() {
    val kept = activity.getSharedPreferences(KEPT, Context.MODE_PRIVATE)
    if (Ground.isFree(activity) || kept.getBoolean(BATTERY, false)) return
    kept.edit().putBoolean(BATTERY, true).apply()
    try {
      Ground.askBattery(activity)
    } catch (_: Exception) {
      // Some makers took that page away. The card stays.
    }
  }

  /** A web page, in a tab over the app: closing it comes back here. */
  @Command
  fun browse(invoke: Invoke) = attempt(invoke) {
    val address = Uri.parse(invoke.parseArgs(BrowseArgs::class.java).to)
    require(address.scheme == "https")
    val colours = CustomTabColorSchemeParams.Builder().setToolbarColor(activity.getColor(R.color.background)).build()
    val tab = CustomTabsIntent.Builder().setDefaultColorSchemeParams(colours).setShowTitle(true).build()
    tab.launchUrl(activity, address)
    JSObject()
  }

  /** Android's own list of apps to send a text with. */
  @Command
  fun share(invoke: Invoke) = attempt(invoke) {
    val text = invoke.parseArgs(ShareArgs::class.java).text
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    activity.startActivity(Intent.createChooser(send, null))
    JSObject()
  }

  /** The address it was opened with, once. Any page can open the app: it is only text to read. */
  @Command
  fun opened(invoke: Invoke) = attempt(invoke) {
    val address = activity.intent?.dataString?.take(LONGEST)
    activity.intent = Intent()
    JSObject().put("address", address)
  }

  @Command
  fun notices(invoke: Invoke) = attempt(invoke) {
    val room = invoke.parseArgs(NoticeArgs::class.java).room
    JSObject().put("allowed", Notices.allowed(activity)).put("to", Notices.addressOf(activity, room))
  }

  /** Android asks the person first. Without an answer from its service, it is not possible here. */
  @Command
  fun noticesOn(invoke: Invoke) {
    val args = invoke.parseArgs(NoticeArgs::class.java)
    val key = args.key ?: return invoke.reject("key")
    activity.runOnUiThread {
      askToNotify { yes ->
        if (!yes) return@askToNotify invoke.resolve(JSObject().put("allowed", false))
        val late = Handler(Looper.getMainLooper())
        late.postDelayed({ Notices.giveUp(args.room) }, PATIENCE)
        Notices.turnOn(activity.applicationContext, args.room, key) { to ->
          late.removeCallbacksAndMessages(null)
          invoke.resolve(JSObject().put("allowed", true).put("to", to))
        }
      }
    }
  }

  @Command
  fun noticesOff(invoke: Invoke) = attempt(invoke) {
    Notices.turnOff(activity, invoke.parseArgs(NoticeArgs::class.java).room)
    JSObject()
  }

  @Command
  fun noticeTexts(invoke: Invoke) = attempt(invoke) {
    Notices.keepTexts(activity, invoke.parseArgs(TextArgs::class.java).texts)
    JSObject()
  }

  private fun askToNotify(then: (Boolean) -> Unit) {
    if (Notices.allowed(activity) || Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return then(true)
    (activity as MainActivity).requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS)) { then(it == true) }
  }

  /** What the bars of Android cover of the page, in its own pixels. */
  @Command
  fun bars(invoke: Invoke) = attempt(invoke) {
    val covered = (activity as MainActivity).covered
    val density = activity.resources.displayMetrics.density
    JSObject().put("top", (covered.top / density).toDouble()).put("bottom", (covered.bottom / density).toDouble())
  }

  private fun attempt(invoke: Invoke, work: () -> JSObject) {
    try {
      invoke.resolve(work())
    } catch (error: Exception) {
      // Never with what was being kept.
      invoke.reject(error.javaClass.simpleName)
    }
  }

  private companion object {
    const val LONGEST = 8000
    const val KEPT = "asked"
    const val BATTERY = "battery"
    const val PATIENCE = 20_000L
  }
}
