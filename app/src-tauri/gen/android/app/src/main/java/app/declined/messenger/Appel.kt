package app.declined.messenger

import android.Manifest
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.Person
import androidx.core.app.ServiceCompat
import org.json.JSONArray
import org.json.JSONObject

/** Appel entrant quand l'appli n'est pas à l'écran. Devant, la page sonne et affiche tout elle-même. */
object Sonnerie {
    private const val DUREE = 45_000L

    /** Conversation qui sonne : la fin d'un autre appel ne la fait pas taire. */
    @Volatile private var salonQuiSonne: String? = null
    private var nomAffiche = false
    private var vibration = false

    fun debut(c: Context, salon: String, nom: String, devant: Boolean, vibre: Boolean) {
        salonQuiSonne = salon
        // Devant, la page sonne et affiche tout : il ne reste que la vibration.
        if (devant) return run { if (vibre) Vibrations.sonner(c, DUREE) }
        // Pendant un partage d'écran, ceux qui regardent n'ont pas à savoir qui m'appelle.
        val qui = if (Ecran.actif) "Appel Declined" else nom.ifBlank { "Appel Declined" }
        nomAffiche = qui != "Appel Declined"
        vibration = vibre
        val refuser = PendingIntent.getBroadcast(c, 2, Intent(c, Refus::class.java).putExtra("salon", salon), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val repondre = Avis.ouvrir(c, 3, "repondre" to salon)
        val plein = PendingIntent.getActivity(c, 4, AppelActivity.intention(c, salon, qui), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val canal = if (vibre) Avis.APPELS else Avis.APPELS_CALMES
        val n = Avis.base(c, canal)
            .setContentTitle(qui)
            .setContentText("Appel entrant")
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setPriority(NotificationCompat.PRIORITY_MAX)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(Avis.base(c, Avis.APPELS).setContentTitle("Declined").setContentText("Appel entrant").build())
            .setStyle(NotificationCompat.CallStyle.forIncomingCall(Person.Builder().setName(qui).setImportant(true).build(), refuser, repondre))
            .setFullScreenIntent(plein, true)
            .setContentIntent(plein)
            .setOngoing(true)
            .setTimeoutAfter(DUREE)
            .setGroup("appel")
            .build()
        n.flags = n.flags or android.app.Notification.FLAG_INSISTENT // sonne jusqu'à une réponse
        c.getSystemService(NotificationManager::class.java).notify(Avis.N_SONNERIE, n)
    }

    /** Un partage d'écran commence pendant que ça sonne : le nom disparaît, l'appel reste. */
    fun masquer(c: Context) {
        val salon = salonQuiSonne ?: return
        if (nomAffiche) debut(c, salon, "", false, vibration)
    }

    fun fin(c: Context, salon: String? = null) {
        if (salon != null && salonQuiSonne != null && salon != salonQuiSonne) return
        salonQuiSonne = null
        nomAffiche = false
        Vibrations.taire(c)
        c.getSystemService(NotificationManager::class.java).cancel(Avis.N_SONNERIE)
        AppelActivity.fermer()
    }
}

class Refus : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) {
        Sonnerie.fin(c)
        Natif.dire("refuser", "salon" to i.getStringExtra("salon"))
    }
}

class Raccrocher : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) = Natif.dire("raccrocher", "oui" to true)
}

/** Pendant un appel : le micro reste ouvert quand on change d'appli ou que l'écran s'éteint. */
class Appel : Service() {
    companion object {
        private val fil = Handler(Looper.getMainLooper())

        fun regler(c: Context, oui: Boolean) {
            Etat.enAppel = oui
            fil.post {
                Sonnerie.fin(c)
                if (oui) {
                    Son.prendre(c)
                    lancer(c)
                } else {
                    Ecran.arreter(false)
                    c.stopService(Intent(c, Appel::class.java))
                    Son.rendre(c)
                }
            }
        }

        /** À rappeler quand le micro ou la caméra vient d'être autorisé : le service doit l'annoncer. */
        fun lancer(c: Context): Boolean {
            if (!Etat.enAppel) return false
            return try {
                c.startForegroundService(Intent(c, Appel::class.java)) != null
            } catch (_: IllegalStateException) {
                false // L'appli n'est plus à l'écran : l'appel vit tant qu'Android ne l'arrête pas.
            } catch (_: SecurityException) {
                false
            }
        }
    }

    private var eveil: PowerManager.WakeLock? = null

    override fun onBind(i: Intent?): IBinder? = null

    override fun onStartCommand(i: Intent?, options: Int, id: Int): Int {
        val fin = PendingIntent.getBroadcast(this, 5, Intent(this, Raccrocher::class.java), PendingIntent.FLAG_IMMUTABLE)
        val moi = Person.Builder().setName("Appel Declined").setImportant(true).build()
        val n = Avis.base(this, Avis.EN_COURS)
            .setContentTitle("Appel en cours")
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setStyle(NotificationCompat.CallStyle.forOngoingCall(moi, fin))
            .setUsesChronometer(true)
            .setOngoing(true)
            .setGroup("appel")
            .setContentIntent(Avis.ouvrir(this, 6))
            .build()
        fun permis(p: String) = checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED
        var genre = ServiceInfo.FOREGROUND_SERVICE_TYPE_PHONE_CALL
        if (Build.VERSION.SDK_INT >= 30) {
            if (permis(Manifest.permission.RECORD_AUDIO)) genre = genre or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            if (permis(Manifest.permission.CAMERA)) genre = genre or ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA
        }
        if (Ecran.actif) genre = genre or ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
        val admis = runCatching { ServiceCompat.startForeground(this, Avis.N_APPEL, n, genre) }.isSuccess
        if (Ecran.actif) {
            val seul = genre and ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION.inv()
            // Partage refusé : il s'annule, l'appel continue.
            val reste = admis || runCatching { ServiceCompat.startForeground(this, Avis.N_APPEL, n, seul) }.isSuccess
            Ecran.pret(admis)
            if (!reste) stopSelf()
        } else if (!admis) stopSelf()
        if (eveil == null) {
            eveil = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "declined:appel").apply { acquire(6 * 3_600_000L) }
        }
        return START_NOT_STICKY
    }

    override fun onConfigurationChanged(c: android.content.res.Configuration) {
        super.onConfigurationChanged(c)
        Ecran.tourner()
    }

    override fun onTaskRemoved(i: Intent?) = Natif.dire("raccrocher", "oui" to true)

    override fun onDestroy() {
        eveil?.let { if (it.isHeld) it.release() }
        eveil = null
        super.onDestroy()
    }
}

/** Où va le son d'un appel. La musique des autres applis se met en pause et reprend après. */
object Son {
    private const val HAUT_PARLEUR = 1
    private const val ECOUTEUR = 2
    private const val BLUETOOTH = 3
    private var demande: AudioFocusRequest? = null
    private var proximite: PowerManager.WakeLock? = null

    private fun audio(c: Context) = c.getSystemService(AudioManager::class.java)

    fun prendre(c: Context) {
        val a = audio(c)
        val usage = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
        val d = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT).setAudioAttributes(usage).setOnAudioFocusChangeListener { f ->
            // Perte passagère : le téléphone sonne ou une autre appli appelle. Une musique, elle, le prend pour de bon : l'appel continue.
            when (f) {
                AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> Natif.dire("son_pris", "oui" to true)
                AudioManager.AUDIOFOCUS_GAIN -> {
                    a.mode = AudioManager.MODE_IN_COMMUNICATION
                    Natif.dire("son_pris", "oui" to false)
                }
            }
        }.build()
        a.requestAudioFocus(d)
        demande = d
        a.mode = AudioManager.MODE_IN_COMMUNICATION
        // Un casque branché ou relié est pris d'office ; sinon le haut-parleur, comme pour un salon vocal.
        if (Build.VERSION.SDK_INT >= 31) {
            val casque = a.availableCommunicationDevices.firstOrNull { it.type != AudioDeviceInfo.TYPE_BUILTIN_SPEAKER && it.type != AudioDeviceInfo.TYPE_BUILTIN_EARPIECE }
            choisir(c, (casque ?: a.availableCommunicationDevices.firstOrNull { it.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER } ?: return).id)
        } else if (!casqueBranche(a)) choisir(c, HAUT_PARLEUR)
    }

    fun rendre(c: Context) {
        val a = audio(c)
        if (Build.VERSION.SDK_INT >= 31) a.clearCommunicationDevice()
        else @Suppress("DEPRECATION") {
            a.isSpeakerphoneOn = false
            a.stopBluetoothSco()
        }
        a.mode = AudioManager.MODE_NORMAL
        demande?.let(a::abandonAudioFocusRequest)
        demande = null
        oreille(c, false)
    }

    private fun casqueBranche(a: AudioManager) = a.getDevices(AudioManager.GET_DEVICES_OUTPUTS).any {
        it.type == AudioDeviceInfo.TYPE_WIRED_HEADSET || it.type == AudioDeviceInfo.TYPE_WIRED_HEADPHONES || it.type == AudioDeviceInfo.TYPE_USB_HEADSET
    }

    fun sorties(c: Context): JSONArray {
        val a = audio(c)
        val l = JSONArray()
        fun plus(id: Int, genre: String, nom: String, ici: Boolean) = l.put(JSONObject().put("id", id).put("kind", genre).put("name", nom).put("current", ici))
        if (Build.VERSION.SDK_INT >= 31) {
            val ici = a.communicationDevice?.id
            for (d in a.availableCommunicationDevices) {
                when (d.type) {
                    AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> plus(d.id, "speaker", "Haut-parleur", d.id == ici)
                    AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> plus(d.id, "earpiece", "Écouteur", d.id == ici)
                    AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET -> plus(d.id, "bluetooth", d.productName.toString(), d.id == ici)
                    else -> plus(d.id, "headset", "Casque", d.id == ici)
                }
            }
        } else @Suppress("DEPRECATION") {
            val bt = a.isBluetoothScoOn
            plus(HAUT_PARLEUR, "speaker", "Haut-parleur", a.isSpeakerphoneOn && !bt)
            plus(ECOUTEUR, if (casqueBranche(a)) "headset" else "earpiece", if (casqueBranche(a)) "Casque" else "Écouteur", !a.isSpeakerphoneOn && !bt)
            if (a.getDevices(AudioManager.GET_DEVICES_OUTPUTS).any { it.type == AudioDeviceInfo.TYPE_BLUETOOTH_SCO }) plus(BLUETOOTH, "bluetooth", "Bluetooth", bt)
        }
        return l
    }

    fun choisir(c: Context, id: Int): Boolean {
        val a = audio(c)
        var ecouteur = false
        val ok = if (Build.VERSION.SDK_INT >= 31) {
            val d = a.availableCommunicationDevices.firstOrNull { it.id == id } ?: return false
            ecouteur = d.type == AudioDeviceInfo.TYPE_BUILTIN_EARPIECE
            a.setCommunicationDevice(d)
        } else @Suppress("DEPRECATION") {
            if (id == BLUETOOTH) a.startBluetoothSco() else a.stopBluetoothSco()
            a.isBluetoothScoOn = id == BLUETOOTH
            a.isSpeakerphoneOn = id == HAUT_PARLEUR
            ecouteur = id == ECOUTEUR && !casqueBranche(a)
            true
        }
        if (ok) oreille(c, ecouteur)
        return ok
    }

    /** Téléphone à l'oreille : l'écran s'éteint, la joue n'appuie sur rien. */
    @Synchronized
    private fun oreille(c: Context, oui: Boolean) {
        val p = c.getSystemService(PowerManager::class.java)
        if (oui && proximite == null && p.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK)) {
            proximite = p.newWakeLock(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK, "declined:oreille").apply { acquire(6 * 3_600_000L) }
        } else if (!oui) {
            proximite?.let { if (it.isHeld) it.release() }
            proximite = null
        }
    }
}
