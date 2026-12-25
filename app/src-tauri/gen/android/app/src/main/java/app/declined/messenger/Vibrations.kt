package app.declined.messenger

import android.app.NotificationManager
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.VibrationEffect
import android.os.Vibrator
import android.view.HapticFeedbackConstants as H

/** Retour tactile des gestes, et vibration d'un appel entrant quand l'appli est à l'écran. */
object Vibrations {
    private val fil = Handler(Looper.getMainLooper())
    private val fin = Runnable { DeclinedApp.ici.getSystemService(Vibrator::class.java).cancel() }

    /** Téléphone en silencieux ou en « Ne pas déranger » : rien ne vibre. */
    private fun permis(c: Context) =
        c.getSystemService(AudioManager::class.java).ringerMode != AudioManager.RINGER_MODE_SILENT &&
            c.getSystemService(NotificationManager::class.java).currentInterruptionFilter <= NotificationManager.INTERRUPTION_FILTER_ALL

    /** Passe par la fenêtre : Android applique alors lui-même « retour tactile » et son intensité. */
    fun geste(force: String) {
        fil.post {
            val v = Etat.fenetre?.window?.decorView ?: return@post
            if (!permis(v.context)) return@post
            val r = Build.VERSION.SDK_INT >= 30
            v.performHapticFeedback(
                when (force) {
                    "appui" -> H.LONG_PRESS
                    "moyen" -> H.VIRTUAL_KEY
                    "valide" -> if (r) H.CONFIRM else H.VIRTUAL_KEY
                    "fort" -> if (r) H.REJECT else H.LONG_PRESS
                    else -> H.CLOCK_TICK
                },
            )
        }
    }

    /** Même rythme que la sonnerie en arrière-plan, jusqu'à `taire` (au plus `duree`). */
    @Suppress("DEPRECATION")
    fun sonner(c: Context, duree: Long) {
        if (!permis(c)) return
        val usage = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE).build()
        c.getSystemService(Vibrator::class.java).vibrate(VibrationEffect.createWaveform(longArrayOf(0, 700, 900), 0), usage)
        fil.removeCallbacks(fin)
        fil.postDelayed(fin, duree)
    }

    fun taire(c: Context) {
        fil.removeCallbacks(fin)
        c.getSystemService(Vibrator::class.java).cancel()
    }
}
