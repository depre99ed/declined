package app.declined.messenger

import android.app.AlarmManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat

/**
 * Service au premier plan qui garde l'appli joignable sans les services de Google. Il ne fait rien lui-même : il
 * empêche Android d'arrêter le processus, prévient le code Rust des changements de réseau, et le laisse travailler
 * quelques secondes pendant le sommeil profond du téléphone.
 */
class Liaison : Service() {
    companion object {
        @Volatile private var active = false
        private const val SANS_FENETRE = "sans_fenetre"

        /** `ouverte` : le coffre est ouvert. Fermé, l'appli ne peut rien recevoir et la notification mentirait. */
        fun regler(c: Context, oui: Boolean, ouverte: Boolean) {
            if (oui == active) return
            if (!oui) {
                // Relancé sans fenêtre, le service attend de savoir si le coffre peut s'ouvrir.
                c.stopService(Intent(c, Liaison::class.java))
                return
            }
            if (ouverte) lancer(c, false)
        }

        fun lancer(c: Context, sansFenetre: Boolean) {
            try {
                c.startForegroundService(Intent(c, Liaison::class.java).putExtra(SANS_FENETRE, sansFenetre))
            } catch (_: IllegalStateException) {
                // Android refuse un lancement depuis l'arrière-plan : la prochaine ouverture le refera.
            }
        }

        fun reveil(c: Context): PendingIntent =
            PendingIntent.getBroadcast(c, 1, Intent(c, Reveil::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

        /** Une fois par quart d'heure au plus : Android n'en accorde guère plus dans le sommeil profond. */
        fun prevoir(c: Context) {
            if (active) c.getSystemService(AlarmManager::class.java).setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + 15 * 60_000, reveil(c))
        }
    }

    private val apres = Handler(Looper.getMainLooper())
    private var reseau: ConnectivityManager.NetworkCallback? = null

    override fun onBind(i: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        active = true
        montrer()
        suivreLeReseau()
        prevoir(this)
    }

    override fun onStartCommand(i: Intent?, options: Int, id: Int): Int {
        montrer()
        // `i` absent : Android relance le service après avoir arrêté l'appli.
        if (Etat.fenetre == null && (i == null || i.getBooleanExtra(SANS_FENETRE, false))) {
            Natif.contexte(applicationContext, true)
            Natif.dire("sans_fenetre", "oui" to true)
        }
        return START_STICKY
    }

    private fun montrer() {
        val n = Avis.base(this, Avis.LIAISON)
            .setContentTitle("Declined reste joignable")
            .setShowWhen(false)
            .setOngoing(true)
            .setSilent(true)
            .setGroup("liaison")
            .setVisibility(NotificationCompat.VISIBILITY_SECRET)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_DEFERRED)
            .setContentIntent(Avis.ouvrir(this, 0))
            .build()
        val genre = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING else 0
        try {
            ServiceCompat.startForeground(this, Avis.N_LIAISON, n, genre)
        } catch (_: IllegalStateException) {
            stopSelf()
        }
    }

    private fun suivreLeReseau() {
        val dire = Runnable { Natif.dire("reseau", "oui" to true) }
        val prevenir = {
            // Un changement arrive en plusieurs nouvelles : une seule reconnexion.
            apres.removeCallbacks(dire)
            apres.postDelayed(dire, 1_000)
            Unit
        }
        val suivi = object : ConnectivityManager.NetworkCallback() {
            private var vu: Pair<Network, String>? = null
            private var comptee: Boolean? = null

            override fun onLinkPropertiesChanged(n: Network, l: LinkProperties) {
                val la = n to l.linkAddresses.joinToString()
                if (vu != null && vu != la) prevenir()
                vu = la
            }

            /** Wi-Fi ou données comptées : les grosses vidéos des amis n'arrivent toutes seules que hors forfait. */
            override fun onCapabilitiesChanged(n: Network, c: NetworkCapabilities) {
                val compte = !c.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                if (compte != comptee) {
                    comptee = compte
                    Natif.dire("compteur", "oui" to compte)
                }
            }

            override fun onLost(n: Network) {
                vu = null
                prevenir()
            }
        }
        getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(suivi)
        reseau = suivi
    }

    /** Fenêtre balayée : le service et le cœur restent, l'appel non (la page portait le micro). */
    override fun onTaskRemoved(i: Intent?) {
        if (Etat.enAppel) Natif.dire("raccrocher", "oui" to true)
    }

    override fun onDestroy() {
        active = false
        apres.removeCallbacksAndMessages(null)
        reseau?.let { getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(it) }
        getSystemService(AlarmManager::class.java).cancel(reveil(this))
        super.onDestroy()
    }
}

/** Sommeil profond : quelques secondes de réseau, le temps d'une relève. */
class Reveil : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) {
        c.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "declined:releve").acquire(12_000)
        Natif.dire("reveil", "oui" to true)
        Liaison.prevoir(c)
    }
}

/** Téléphone allumé, ou appli mise à jour. Éteint dans le manifeste, allumé par le réglage. */
class Demarrage : BroadcastReceiver() {
    companion object {
        fun regler(c: Context, oui: Boolean) {
            val etat = if (oui) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DISABLED
            c.packageManager.setComponentEnabledSetting(ComponentName(c, Demarrage::class.java), etat, PackageManager.DONT_KILL_APP)
        }
    }

    override fun onReceive(c: Context, i: Intent) {
        if (i.action == Intent.ACTION_BOOT_COMPLETED || i.action == Intent.ACTION_MY_PACKAGE_REPLACED) Liaison.lancer(c, true)
    }
}
