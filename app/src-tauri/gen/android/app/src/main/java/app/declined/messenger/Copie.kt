package app.declined.messenger

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle

/** Presse-papiers : une copie gardée est marquée sensible (Android ne l'affiche pas) et s'efface en une minute. */
object Copie {
    private const val NOTRE = "Declined"
    private val apres = Handler(Looper.getMainLooper())
    @Volatile private var gardee = false

    fun copier(c: Context, texte: String, garde: Boolean): Boolean = try {
        val clip = ClipData.newPlainText(NOTRE, texte)
        // Même nom depuis Android 13 (`EXTRA_IS_SENSITIVE`) ; ignoré avant.
        if (garde) clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
        c.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
        gardee = garde
        apres.removeCallbacksAndMessages(null)
        if (garde) apres.postDelayed({ vider(c) }, 60_000)
        true
    } catch (_: RuntimeException) {
        false // texte trop long pour Android, ou refus du fabricant
    }

    /** Seulement si c'est encore le nôtre. En arrière-plan, Android cache le contenu : on efface alors sans regarder. */
    fun vider(c: Context) {
        if (!gardee) return
        val p = c.getSystemService(ClipboardManager::class.java)
        val d: ClipDescription? = runCatching { p.primaryClipDescription }.getOrNull()
        // Devant, Android dit tout : rien à voir veut dire rien à effacer. Derrière, il cache aussi le nôtre.
        if (d == null && Etat.devant || d != null && d.label != NOTRE) return run { gardee = false }
        if (runCatching { p.clearPrimaryClip() }.isSuccess) gardee = false
    }
}
