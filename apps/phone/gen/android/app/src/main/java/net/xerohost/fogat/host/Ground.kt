package net.xerohost.fogat.host

import android.annotation.SuppressLint
import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.annotation.Keep
import java.util.Date
import org.json.JSONArray
import org.json.JSONObject

/**
 * What Fogat needs of Android also with its screen closed: the servers go on
 * without it. Rust calls it from any of its threads.
 */
@Keep
@SuppressLint("StaticFieldLeak") // It is the one of the app, which lasts as long as it does.
object Ground {
  private const val KEPT = "ground"
  private const val LAST_END = "lastEnd"
  private const val MOST_ENDS = 10

  private var context: Context? = null
  private val secrets by lazy { Secrets(here()) }

  private fun here(): Context = checkNotNull(context)

  init {
    System.loadLibrary("fogat_phone")
  }

  /** Rust keeps this class: its own threads could not find it. */
  @JvmStatic
  private external fun begin()

  @Synchronized
  fun settle(app: Context) {
    if (context != null) return
    context = app.applicationContext
    begin()
  }

  /** Never throws: what went wrong is in the answer, without what was being kept. */
  @Keep
  @JvmStatic
  fun call(what: String, with: String): String = try {
    answer(what, JSONObject(with)).toString()
  } catch (error: Throwable) {
    JSONObject().put("error", error.javaClass.simpleName).toString()
  }

  private fun answer(what: String, with: JSONObject): JSONObject {
    val reply = JSONObject()
    when (what) {
      "hold" -> hold(with.getBoolean("on"))
      "readSecret" -> reply.put("value", secrets.read(with.getString("name")))
      "writeSecret" -> {
        val name = with.getString("name")
        // Without a value, it is deleted.
        if (with.isNull("value")) secrets.delete(name) else secrets.write(name, with.getString("value"))
      }
      "battery" -> reply.put("free", isFree(here()))
      "askBattery" -> askBattery(here())
      "ends" -> reply.put("ends", ends())
      else -> throw IllegalArgumentException()
    }
    return reply
  }

  private fun hold(on: Boolean) {
    val service = Intent(here(), HostService::class.java)
    if (on) here().startForegroundService(service) else here().stopService(service)
  }

  private fun isRestricted(context: Context) =
    context.getSystemService(ActivityManager::class.java).isBackgroundRestricted

  /** Whether Android lets the app go on without counting its battery. */
  fun isFree(context: Context): Boolean {
    val power = context.getSystemService(PowerManager::class.java)
    return power.isIgnoringBatteryOptimizations(context.packageName) && !isRestricted(context)
  }

  /** Android shows its own question, and the person answers it. */
  @SuppressLint("BatteryLife")
  fun askBattery(context: Context) {
    // Closed by the person, or by the maker of the phone: only its page opens it again.
    val page = if (isRestricted(context)) {
      Settings.ACTION_APPLICATION_DETAILS_SETTINGS
    } else {
      Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS
    }
    val address = Uri.parse("package:" + context.packageName)
    context.startActivity(Intent(page, address).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
  }

  /** How the app ended since the last time this was asked, the oldest first. */
  private fun ends(): JSONArray {
    val said = JSONArray()
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return said
    val kept = here().getSharedPreferences(KEPT, Context.MODE_PRIVATE)
    val last = kept.getLong(LAST_END, 0)
    val all = here().getSystemService(ActivityManager::class.java)
      .getHistoricalProcessExitReasons(here().packageName, 0, MOST_ENDS)
      .filter { it.timestamp > last }
      .sortedBy { it.timestamp }
    for (end in all) said.put(textOf(end))
    all.lastOrNull()?.let { kept.edit().putLong(LAST_END, it.timestamp).apply() }
    return said
  }

  private fun textOf(end: ApplicationExitInfo): String {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return ""
    return "${Date(end.timestamp)}, reason ${end.reason}, status ${end.status}, " +
      "importance ${end.importance}, memory ${end.pss / 1024} MB, ${end.description ?: "-"}"
  }
}
