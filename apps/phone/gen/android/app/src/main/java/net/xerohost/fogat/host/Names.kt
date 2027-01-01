package net.xerohost.fogat.host

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import java.io.File
import java.io.IOException

/**
 * Programs for Linux look for the servers of names in a file that Android does
 * not have. This keeps one with those of the network the phone uses now.
 */
object Names {
  private const val FILE = "names"
  /** Programs only look at the first ones. */
  private const val MOST = 3
  private var heard = false

  @Synchronized
  fun follow(context: Context) {
    if (heard) return
    heard = true
    val file = File(context.filesDir, FILE)
    val follower = object : ConnectivityManager.NetworkCallback() {
      override fun onLinkPropertiesChanged(network: Network, link: LinkProperties) = write(file, link)
    }
    context.getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(follower)
  }

  private fun write(file: File, link: LinkProperties) {
    val servers = link.dnsServers.mapNotNull { it.hostAddress }.take(MOST)
    if (servers.isEmpty()) return
    try {
      // In the same file, never in a new one: the servers that are on have it open.
      file.writeText(servers.joinToString("") { "nameserver $it\n" })
    } catch (_: IOException) {
      // The previous ones stay.
    }
  }
}
