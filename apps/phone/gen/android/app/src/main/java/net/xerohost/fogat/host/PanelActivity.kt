package net.xerohost.fogat.host

import android.net.Uri
import android.os.Build
import com.google.androidbrowserhelper.trusted.LauncherActivity

/** The panel. It is told when this phone can also host servers, to offer it. */
class PanelActivity : LauncherActivity() {
  override fun getLaunchingUrl(): Uri {
    val address = super.getLaunchingUrl()
    if ("arm64-v8a" !in Build.SUPPORTED_ABIS) return address
    return address.buildUpon().appendQueryParameter("host", "1").build()
  }
}
