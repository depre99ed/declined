package app.declined.messenger

import android.app.Activity
import android.view.WindowManager
import androidx.annotation.RequiresApi
import java.util.function.Consumer

/**
 * Écran filmé (Android 15 et plus). L'image de Declined y est noire, mais la voix d'un appel peut passer par le micro : les
 * personnes de l'appel sont prévenues, comme pour OBS sous Windows.
 */
@RequiresApi(35)
object Enregistrement {
    private val rappel = Consumer<Int> { etat ->
        // Mon propre partage d'écran n'est pas un enregistreur : les personnes de l'appel savent qu'il est en cours.
        val noms = if (!Ecran.actif && etat == WindowManager.SCREEN_RECORDING_STATE_VISIBLE) listOf("Enregistrement de l'écran") else emptyList()
        Natif.dire("enregistre", "noms" to noms.enJson())
    }

    fun suivre(a: Activity) = rappel.accept(a.windowManager.addScreenRecordingCallback(a.mainExecutor, rappel))

    fun oublier(a: Activity) = a.windowManager.removeScreenRecordingCallback(rappel)
}
