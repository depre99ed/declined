package app.declined.messenger

import android.content.Context
import android.content.Intent
import android.net.Uri

/** Le code Rust n'a laissé passer que http et https. */
object Liens {
    fun ouvrir(c: Context, url: String): Boolean = try {
        c.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        true
    } catch (_: Exception) {
        false
    }
}
