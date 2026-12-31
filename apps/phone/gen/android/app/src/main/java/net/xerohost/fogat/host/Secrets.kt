package net.xerohost.fogat.host

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Keys and sessions, encrypted with a key that Android's own store makes and
 * never hands out. The files are the app's, and are not in its backups.
 */
class Secrets(context: Context) {
  private val folder = File(context.noBackupFilesDir, "secrets").apply { mkdirs() }

  private fun file(name: String): AtomicFile {
    require(name.matches(Regex("[A-Za-z0-9._-]{1,80}")) && !name.startsWith("."))
    return AtomicFile(File(folder, name))
  }

  private fun key(): SecretKey {
    val store = KeyStore.getInstance(STORE).apply { load(null) }
    (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
    val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
      .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
      .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
      .setKeySize(256)
      .build()
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).apply { init(spec) }.generateKey()
  }

  @Synchronized
  fun read(name: String): String? {
    val file = file(name)
    if (!file.baseFile.exists()) return null
    val kept = file.readFully()
    val cipher = Cipher.getInstance(CIPHER)
    cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, kept, 0, IV))
    // One secret in the place of another is not accepted.
    cipher.updateAAD(name.toByteArray())
    return String(cipher.doFinal(kept, IV, kept.size - IV))
  }

  @Synchronized
  fun write(name: String, value: String) {
    val cipher = Cipher.getInstance(CIPHER)
    cipher.init(Cipher.ENCRYPT_MODE, key())
    cipher.updateAAD(name.toByteArray())
    val sealed = cipher.iv + cipher.doFinal(value.toByteArray())
    val file = file(name)
    val out = file.startWrite()
    try {
      out.write(sealed)
      file.finishWrite(out)
    } catch (error: Exception) {
      file.failWrite(out)
      throw error
    }
  }

  @Synchronized
  fun delete(name: String) = file(name).delete()

  private companion object {
    const val STORE = "AndroidKeyStore"
    const val ALIAS = "fogat-secrets"
    const val CIPHER = "AES/GCM/NoPadding"
    /** Android makes it, always of this size. */
    const val IV = 12
  }
}
