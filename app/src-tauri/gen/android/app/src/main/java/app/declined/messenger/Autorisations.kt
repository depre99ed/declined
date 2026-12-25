package app.declined.messenger

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import org.json.JSONObject

object Autorisations {
    private fun permis(c: Context, p: String) = c.checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED

    private fun a(c: Context, quoi: String): Boolean = when (quoi) {
        "notifications" -> c.getSystemService(NotificationManager::class.java).areNotificationsEnabled()
        "battery" -> c.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(c.packageName)
        "fullscreen" -> Build.VERSION.SDK_INT < 34 || c.getSystemService(NotificationManager::class.java).canUseFullScreenIntent()
        "install" -> c.packageManager.canRequestPackageInstalls()
        "microphone" -> permis(c, Manifest.permission.RECORD_AUDIO)
        "camera" -> permis(c, Manifest.permission.CAMERA)
        else -> false
    }

    /** `open` et `answer` : conversation à montrer et appel à décrocher, donnés une seule fois. */
    fun etat(c: Context): JSONObject {
        val j = JSONObject().put("fingerprint", Coffre.lecteur())
        for (q in listOf("notifications", "battery", "fullscreen", "install", "microphone", "camera")) j.put(q, a(c, q))
        j.put("open", Etat.salonDemande ?: JSONObject.NULL).put("answer", Etat.appelAccepte ?: JSONObject.NULL)
        Etat.salonDemande = null
        Etat.appelAccepte = null
        return j
    }

    @SuppressLint("BatteryLife") // Une messagerie sans les services de Google n'a pas d'autre moyen d'être réveillée.
    fun demander(w: MainActivity, quoi: String, id: Int) {
        val fini = { Natif.repondre(id, a(w, quoi)) }
        if (a(w, quoi)) return fini()
        val moi = Uri.parse("package:" + w.packageName)
        when (quoi) {
            "notifications" ->
                if (Build.VERSION.SDK_INT >= 33 && !permis(w, Manifest.permission.POST_NOTIFICATIONS)) w.permission(Manifest.permission.POST_NOTIFICATIONS, fini)
                else w.reglage(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, w.packageName), fini)
            "microphone" -> w.permission(Manifest.permission.RECORD_AUDIO) { Appel.lancer(w); fini() }
            "camera" -> w.permission(Manifest.permission.CAMERA) { Appel.lancer(w); fini() }
            "battery" -> w.reglage(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, moi), fini)
            "install" -> w.reglage(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, moi), fini)
            "fullscreen" -> w.reglage(Intent("android.settings.MANAGE_APP_USE_FULL_SCREEN_INTENT", moi), fini)
            else -> fini()
        }
    }
}
