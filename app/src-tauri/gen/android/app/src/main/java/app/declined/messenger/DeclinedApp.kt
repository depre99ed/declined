package app.declined.messenger

import android.app.Application
import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioManager
import java.io.File

/** Premier code exécuté, qu'Android ouvre une fenêtre, relance le service ou finisse de démarrer. */
class DeclinedApp : Application() {
    companion object {
        lateinit var ici: DeclinedApp
            private set
    }

    override fun onCreate() {
        super.onCreate()
        ici = this
        Avis.canaux(this)
        // Ni une autre appli ni l'enregistreur d'écran ne captent nos sons (voir aussi le manifeste).
        getSystemService(AudioManager::class.java).setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_NONE)
        // `noBackupFilesDir` : jamais dans une sauvegarde ni un transfert vers un autre téléphone.
        Natif.preparer(noBackupFilesDir.path, applicationInfo.nativeLibraryDir)
        oublierLaPage()
        val ecran = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                if (i.action == Intent.ACTION_USER_PRESENT) return Avis.masquer(c, Ecran.actif)
                if (!getSystemService(KeyguardManager::class.java).isDeviceSecure) return
                Avis.masquer(c, true)
                Natif.dire("ecran_verrouille", "oui" to true)
            }
        }
        registerReceiver(ecran, IntentFilter(Intent.ACTION_SCREEN_OFF).apply { addAction(Intent.ACTION_USER_PRESENT) })
    }

    /** Aucun compte (jamais créé, ou tout vient d'être effacé) : les fichiers du moteur d'affichage partent aussi. */
    private fun oublierLaPage() {
        File(cacheDir, "photo").deleteRecursively() // photo prise juste avant un arrêt brutal
        // Rapports de plantage du moteur d'affichage : des morceaux de mémoire, donc de messages.
        for (d in listOf("Crashpad", "Crash Reports")) File(cacheDir, "WebView/$d").deleteRecursively()
        if (File(noBackupFilesDir, "data/vault.header").exists()) return
        dataDir.listFiles { f -> f.name.startsWith("app_webview") }?.forEach { it.deleteRecursively() }
        cacheDir.deleteRecursively()
        File(noBackupFilesDir, "tor").deleteRecursively()
    }
}
