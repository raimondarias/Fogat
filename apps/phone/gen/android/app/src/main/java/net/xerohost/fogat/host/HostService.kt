package net.xerohost.fogat.host

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

/**
 * While a server is on, Android has to know that the app is doing something the
 * person asked for: without this and its notice it closes everything as soon as
 * the screen goes off.
 */
class HostService : Service() {
  private var awake: PowerManager.WakeLock? = null
  private var wifi: WifiManager.WifiLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val notice = notice()
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
      startForeground(NOTICE, notice, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
    } else {
      startForeground(NOTICE, notice)
    }
    if (awake == null) {
      awake = getSystemService(PowerManager::class.java)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "fogat:servers")
        .apply { acquire() }
      @Suppress("DEPRECATION")
      wifi = (applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager)
        .createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "fogat:servers")
        .apply { acquire() }
    }
    // Without the app there are no servers to hold: it must not come back alone.
    return START_NOT_STICKY
  }

  override fun onDestroy() {
    wifi?.release()
    awake?.release()
    super.onDestroy()
  }

  private fun notice(): Notification {
    val channel = NotificationChannel(CHANNEL, getString(R.string.servers_channel), NotificationManager.IMPORTANCE_LOW)
    getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
    return Notification.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.ic_notice)
      .setContentTitle(getString(R.string.servers_on))
      .setContentText(getString(R.string.servers_open))
      .setContentIntent(open)
      .setOngoing(true)
      .build()
  }

  companion object {
    private const val CHANNEL = "servers"
    private const val NOTICE = 1
  }
}
