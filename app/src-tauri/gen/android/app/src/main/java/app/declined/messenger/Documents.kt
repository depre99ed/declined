package app.declined.messenger

import android.net.Uri
import android.provider.OpenableColumns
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

    private fun nomDe(u: Uri): String? = runCatching {
        resolveur.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
    }.getOrNull()
}
