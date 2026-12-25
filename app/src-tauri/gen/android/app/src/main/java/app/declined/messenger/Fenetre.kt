package app.declined.messenger

import android.app.Activity
import android.os.Build
import android.view.View
import android.view.WindowManager
import android.view.contentcapture.ContentCaptureManager

object Fenetre {
    /** Ni capture, ni enregistrement, ni aperçu dans les applis récentes, ni fenêtre d'une autre appli par-dessus. */
    fun proteger(a: Activity) {
        if (!essai()) {
            a.window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
            if (Build.VERSION.SDK_INT >= 33) a.setRecentsScreenshotEnabled(false)
        }
        if (Build.VERSION.SDK_INT >= 31) a.window.setHideOverlayWindows(true)
        // Rien pour l'assistant ni pour les suggestions du téléphone.
        a.getSystemService(ContentCaptureManager::class.java)?.isContentCaptureEnabled = false
        a.window.decorView.apply {
            if (Build.VERSION.SDK_INT >= 30) importantForContentCapture = View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
            // Android 14 : seuls les vrais outils d'accessibilité (TalkBack…) lisent encore cette fenêtre.
            if (Build.VERSION.SDK_INT >= 34) setAccessibilityDataSensitive(View.ACCESSIBILITY_DATA_SENSITIVE_YES)
        }
        // Relu sur la fenêtre : l'interface dit ce qui est, pas ce qui était prévu.
        if (a is MainActivity) Etat.protegee = a.window.attributes.flags and WindowManager.LayoutParams.FLAG_SECURE != 0
    }

    /** Captures des essais automatiques : version de développement, et réglage posé par un câble. */
    private fun essai(): Boolean = BuildConfig.DEBUG && runCatching {
        ProcessBuilder("getprop", "debug.declined.capture").start().inputStream.bufferedReader().readText().trim() == "1"
    }.getOrDefault(false)
}
