package app.declined.messenger

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.os.Build
import java.io.File
import kotlin.concurrent.thread

/**
 * Installe un APK dont le code Rust a déjà vérifié la signature hybride, la taille et l'empreinte. Revérifié ici :
 * même appli, même certificat, version plus récente. Android demande ensuite l'accord de la personne.
 */
/** Une protection des Samsung refuse toute appli venue d'ailleurs que d'un magasin, mises à jour comprises. */
private const val BLOCAGE = " Sur un Samsung, éteins « Auto Blocker » le temps d'installer (Réglages, Sécurité et confidentialité), puis rallume-le."

object MiseAJour {
    @Volatile var enAttente = 0

    fun installer(w: MainActivity, chemin: String, id: Int) {
        val f = File(chemin)
        val pb = refus(w, f)
        if (pb != null) return Natif.repondre(id, pb)
        enAttente = id
        thread {
            try {
                val pi = w.packageManager.packageInstaller
                val p = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                p.setAppPackageName(w.packageName)
                p.setSize(f.length())
                pi.openSession(pi.createSession(p)).use { s ->
                    s.openWrite("base.apk", 0, f.length()).use { sortie ->
                        f.inputStream().use { it.copyTo(sortie, 1 shl 16) }
                        s.fsync(sortie)
                    }
                    val drapeaux = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
                    s.commit(PendingIntent.getBroadcast(w, 7, Intent(w, Suite::class.java), drapeaux).intentSender)
                }
            } catch (e: Exception) {
                finir("Installation impossible.")
            }
        }
    }

    fun finir(r: Any?) {
        val id = enAttente
        enAttente = 0
        if (id != 0) Natif.repondre(id, r)
    }

    private fun refus(c: Context, f: File): String? {
        val pm = c.packageManager
        val neuf = pm.getPackageArchiveInfo(f.path, PackageManager.GET_SIGNING_CERTIFICATES) ?: return "Ce fichier n'est pas une appli Android."
        val ici = pm.getPackageInfo(c.packageName, PackageManager.GET_SIGNING_CERTIFICATES)
        if (neuf.packageName != c.packageName) return "Ce n'est pas Declined : refusé."
        if (neuf.longVersionCode <= ici.longVersionCode) return "Cette version n'est pas plus récente."
        if (certificats(neuf) != certificats(ici) || certificats(ici).isEmpty()) return "Cette mise à jour ne porte pas le certificat de Declined : refusée."
        return null
    }

    private fun certificats(p: PackageInfo): Set<String> = p.signingInfo?.apkContentsSigners?.map { it.toCharsString() }?.toSet() ?: emptySet()
}

/** Ce que dit l'installateur d'Android. */
class Suite : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) {
        when (i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val demande = i.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return MiseAJour.finir("Installation impossible.")
                Etat.fenetre?.startActivity(demande) ?: MiseAJour.finir(null)
            }
            PackageInstaller.STATUS_SUCCESS -> MiseAJour.finir("ok") // jamais vu en pratique : Android arrête l'appli avant
            PackageInstaller.STATUS_FAILURE_ABORTED -> MiseAJour.finir(null)
            PackageInstaller.STATUS_FAILURE_STORAGE -> MiseAJour.finir("Plus assez de place pour installer la mise à jour.")
            PackageInstaller.STATUS_FAILURE_CONFLICT -> MiseAJour.finir("Cette mise à jour ne porte pas le certificat de Declined : refusée.")
            else -> MiseAJour.finir("Android a refusé l'installation." + if (Build.MANUFACTURER.equals("samsung", true)) BLOCAGE else "")
        }
    }
}
