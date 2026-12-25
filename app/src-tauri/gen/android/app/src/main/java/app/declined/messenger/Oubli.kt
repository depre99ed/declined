package app.declined.messenger

import android.app.NotificationManager
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.webkit.CookieManager
import android.webkit.WebStorage
import java.io.File

/** Ne rien laisser derrière soi. Le coffre lui-même est effacé par le code Rust. */
object Oubli {
    private val fil = Handler(Looper.getMainLooper())

    /** Effacement d'urgence, ou trop de mots de passe faux. */
    fun tout(c: Context) {
        Coffre.oublier()
        c.getSystemService(NotificationManager::class.java).cancelAll()
        fil.post {
            Copie.vider(c)
            WebStorage.getInstance().deleteAllData()
            CookieManager.getInstance().removeAllCookies(null)
            Etat.fenetre?.oublierPage()
            Etat.salonDemande = null
            Etat.appelAccepte = null
        }
        File(c.cacheDir, "photo").deleteRecursively()
        // Les ordres d'effacement ont une minute pour partir chez les amis. Ensuite la mémoire du processus part aussi, et
        // les fichiers du moteur d'affichage avec le prochain lancement (DeclinedApp.oublierLaPage).
        // Sauf si un nouveau compte a été créé entre-temps.
        fil.postDelayed({ if (!Etat.devant && !File(c.noBackupFilesDir, "data/vault.header").exists()) mourir() }, 65_000)
    }

    /** L'écran vient de s'éteindre : le temps de fermer le coffre, le téléphone ne s'endort pas. */
    fun finir(c: Context) = c.getSystemService(android.os.PowerManager::class.java).newWakeLock(android.os.PowerManager.PARTIAL_WAKE_LOCK, "declined:fermeture").acquire(12_000)

    /** Coffre fermé et fenêtre cachée : arrêter le processus est la seule façon sûre de vider sa mémoire. */
    fun mourir() {
        fil.post {
            DeclinedApp.ici.stopService(android.content.Intent(DeclinedApp.ici, Liaison::class.java)) // sinon Android le relancerait
            Etat.fenetre?.finishAndRemoveTask()
            fil.postDelayed({ Process.killProcess(Process.myPid()) }, 400)
        }
    }
}
