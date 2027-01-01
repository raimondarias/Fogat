package net.xerohost.fogat.host

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import org.json.JSONObject
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.UnifiedPush
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage
import java.util.concurrent.ConcurrentHashMap

/** What the notices need with the app closed: where each PC sends them, its name and the texts. */
object Notices {
  private const val CHANNEL = "alerts"
  private const val TEXTS = "texts"

  /** Who waits for the address of each PC. */
  private val waiting = ConcurrentHashMap<String, (JSONObject?) -> Unit>()

  private fun kept(context: Context) = context.getSharedPreferences("notices", Context.MODE_PRIVATE)
  private fun place(room: String) = "to-$room"

  fun allowed(context: Context): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
      context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

  fun addressOf(context: Context, room: String): JSONObject? =
    kept(context).getString(place(room), null)?.let { JSONObject(it) }

  /** `done` gets nothing when the phone has no service for it. */
  fun turnOn(context: Context, room: String, key: String, done: (JSONObject?) -> Unit) {
    waiting[room] = done
    try {
      // Always the one of the phone itself: a PC only sends them to known services.
      UnifiedPush.saveDistributor(context, context.packageName)
      UnifiedPush.register(context, instance = room, vapid = key)
    } catch (_: Exception) {
      answer(room, null)
    }
  }

  fun turnOff(context: Context, room: String) {
    kept(context).edit().remove(place(room)).apply()
    UnifiedPush.unregister(context, room)
  }

  fun giveUp(room: String) = answer(room, null)

  private fun answer(room: String, address: JSONObject?) {
    waiting.remove(room)?.invoke(address)
  }

  fun arrived(context: Context, room: String, endpoint: PushEndpoint) {
    val keys = endpoint.pubKeySet ?: return answer(room, null)
    val address = JSONObject().put("endpoint", endpoint.url).put("p256dh", keys.pubKey).put("auth", keys.auth)
    kept(context).edit().putString(place(room), address.toString()).apply()
    answer(room, address)
  }

  fun lost(context: Context, room: String) {
    kept(context).edit().remove(place(room)).apply()
    answer(room, null)
  }

  fun keepTexts(context: Context, texts: String) = kept(context).edit().putString(TEXTS, texts).apply()

  fun show(context: Context, room: String, notice: JSONObject) {
    if (!allowed(context)) return
    val texts = JSONObject(kept(context).getString(TEXTS, null) ?: return)
    val (kind, server) = notice.getString("kind") to notice.getString("server")
    val of = texts.getJSONObject("kinds").optJSONArray(kind) ?: return
    val from = texts.getJSONObject("names").optString(room)
    val manager = context.getSystemService(NotificationManager::class.java)
    manager.createNotificationChannel(
      NotificationChannel(CHANNEL, texts.getString("title"), NotificationManager.IMPORTANCE_HIGH),
    )
    val open = Intent(Intent.ACTION_VIEW, Uri.parse("fogat://open#pc=$room"), context, MainActivity::class.java)
    val touched = PendingIntent.getActivity(
      context, room.hashCode(), open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
    val text = of.getString(1)
    val shown = Notification.Builder(context, CHANNEL)
      .setSmallIcon(R.drawable.ic_notice)
      .setContentTitle(of.getString(0).replace("{server}", server))
      .setContentText(if (from.isEmpty()) text else "$from: $text")
      .setContentIntent(touched)
      .setAutoCancel(true)
      .build()
    // The same problem of the same server again takes the place of the previous one.
    manager.notify("$room-$kind-$server", 2, shown)
  }
}

/** What arrives from the PCs. It comes encrypted for this phone: nobody on the way reads it. */
class NoticeService : PushService() {
  override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) = Notices.arrived(this, instance, endpoint)

  override fun onMessage(message: PushMessage, instance: String) {
    if (!message.decrypted) return
    try {
      Notices.show(this, instance, JSONObject(String(message.content)))
    } catch (_: org.json.JSONException) {
      // Not one of ours.
    }
  }

  override fun onRegistrationFailed(reason: FailedReason, instance: String) = Notices.giveUp(instance)

  override fun onUnregistered(instance: String) = Notices.lost(this, instance)
}
