package net.xerohost.fogat.host

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.PowerManager
import android.provider.Settings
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
class PanelArgs {
  lateinit var to: String
}

/** What only Android can do for Fogat. The page has no permission to call it. */
@TauriPlugin
class HostPlugin(private val activity: Activity) : Plugin(activity) {
  private val secrets by lazy { Secrets(activity.applicationContext) }

  @Command
  fun hold(invoke: Invoke) {
    val service = Intent(activity, HostService::class.java)
    attempt(invoke) {
      if (invoke.parseArgs(HoldArgs::class.java).on) activity.startForegroundService(service)
      else activity.stopService(service)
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

  /** The panel with the PCs: at what `to` says, in the part of the address after the #. */
  @Command
  fun panel(invoke: Invoke) = attempt(invoke) {
    val to = invoke.parseArgs(PanelArgs::class.java).to
    require(to.matches(Regex("[A-Za-z0-9_=-]{1,120}")))
    val address = Uri.parse(activity.getString(R.string.site_url)).buildUpon().encodedFragment(to).build()
    val panel = Intent(Intent.ACTION_VIEW, address, activity, PanelActivity::class.java)
    activity.startActivity(panel.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    JSObject()
  }

  /** A web page, in the browser. */
  @Command
  fun browse(invoke: Invoke) = attempt(invoke) {
    val address = Uri.parse(invoke.parseArgs(PanelArgs::class.java).to)
    require(address.scheme == "https")
    activity.startActivity(Intent(Intent.ACTION_VIEW, address))
    JSObject()
  }

  /** What it said on opening this. Any page can open it: it is only text to show. */
  @Command
  fun opened(invoke: Invoke) = attempt(invoke) {
    JSObject().put("text", activity.intent?.data?.getQueryParameter("with")?.take(LONGEST))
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
  }
}
