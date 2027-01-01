package net.xerohost.fogat.host

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.provider.Settings
import androidx.browser.customtabs.CustomTabColorSchemeParams
import androidx.browser.customtabs.CustomTabsIntent
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class HoldArgs {
  var on: Boolean = false
}

@InvokeArg
class SecretArgs {
  lateinit var name: String
  var value: String? = null
}

@InvokeArg
class BrowseArgs {
  lateinit var to: String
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
class HostPlugin(private val activity: Activity) : Plugin(activity) {
  private var asked = false
  private val secrets by lazy { Secrets(activity.applicationContext) }

  @Command
  fun hold(invoke: Invoke) {
    val service = Intent(activity, HostService::class.java)
    attempt(invoke) {
      if (invoke.parseArgs(HoldArgs::class.java).on) {
        activity.startForegroundService(service)
        // Its notice is what says that there is something on. Android asks once or twice, never more.
        if (!asked) activity.runOnUiThread { askToNotify {} }
        asked = true
      } else activity.stopService(service)
      JSObject()
    }
  }

  @Command
  fun readSecret(invoke: Invoke) = attempt(invoke) {
    JSObject().put("value", secrets.read(invoke.parseArgs(SecretArgs::class.java).name))
  }

  /** Without a value, it is deleted. */
  @Command
  fun writeSecret(invoke: Invoke) = attempt(invoke) {
    val (name, value) = invoke.parseArgs(SecretArgs::class.java).let { it.name to it.value }
    if (value == null) secrets.delete(name) else secrets.write(name, value)
    JSObject()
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

  /** Whether Android lets the app go on without counting its battery. */
  @Command
  fun battery(invoke: Invoke) = attempt(invoke) {
    val power = activity.getSystemService(PowerManager::class.java)
    JSObject().put("free", power.isIgnoringBatteryOptimizations(activity.packageName))
  }

  /** Android shows its own question, and the person answers it. */
  @Command
  fun askBattery(invoke: Invoke) = attempt(invoke) {
    val address = Uri.parse("package:" + activity.packageName)
    activity.startActivity(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, address))
    JSObject()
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
    const val PATIENCE = 20_000L
  }
}
