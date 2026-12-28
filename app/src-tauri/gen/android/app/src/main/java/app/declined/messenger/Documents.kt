package app.declined.messenger

import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.net.Uri
import android.provider.OpenableColumns
import java.io.ByteArrayOutputStream
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger

/** Documents prêtés par le sélecteur d'Android, connus du code Rust par un numéro et un nom : `/document/7/photo.jpg`. */
object Documents {
    private val prets = ConcurrentHashMap<Int, Uri>()
    private val suite = AtomicInteger(1)
    private val resolveur get() = DeclinedApp.ici.contentResolver

    fun prendre(u: Uri, nom: String? = null): String {
        val n = suite.getAndIncrement()
        if (prets.size > 500) prets.keys.minOrNull()?.let(prets::remove)
        prets[n] = u
        val propre = (nom ?: nomDe(u) ?: "fichier").replace(Regex("[/\\\\\\p{Cntrl}]"), "_").take(200).ifBlank { "fichier" }
        return "/document/$n/$propre"
    }

    /** Un fichier resté dans le nuage arrive par un tuyau : ni taille ni retour en arrière, donc inutilisable. */
    fun lisible(u: Uri): Boolean = runCatching { resolveur.openFileDescriptor(u, "r")?.use { it.statSize >= 0 } }.getOrNull() ?: false

    fun ouvrir(n: Int, ecrire: Boolean): Int = try {
        prets[n]?.let { resolveur.openFileDescriptor(it, if (ecrire) "rwt" else "r")?.detachFd() } ?: -1
    } catch (_: Exception) {
        -1
    }

    /** Photo que le code Rust ne lit pas (HEIC, AVIF) ou trop grande : décodée ici, réduite, dans le bon sens. */
    fun image(n: Int, cote: Int): ByteArray? = runCatching {
        val s = ImageDecoder.createSource(resolveur, prets[n] ?: return null)
        val b = ImageDecoder.decodeBitmap(s) { d, i, _ ->
            d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            val k = minOf(1.0, cote / maxOf(i.size.width, i.size.height).toDouble())
            d.setTargetSize(maxOf(1, (i.size.width * k).toInt()), maxOf(1, (i.size.height * k).toInt()))
        }
        ByteArrayOutputStream().also { b.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
    }.getOrNull()

    private fun nomDe(u: Uri): String? = runCatching {
        resolveur.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
    }.getOrNull()
}
