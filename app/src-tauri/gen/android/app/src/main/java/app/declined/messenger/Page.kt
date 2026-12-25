package app.declined.messenger

import android.net.Uri
import android.os.Build
import android.util.Base64
import android.view.View
import android.view.textclassifier.TextClassifier
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.ServiceWorkerControllerCompat
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.util.concurrent.Executors

/**
 * La page qui affiche l'appli. Elle n'a aucun accès au réseau : ses fichiers viennent de l'APK, ses données du
 * code Rust. Trois barrières, indépendantes de la politique de contenu de la page elle-même.
 */
object Page {
    private const val ORIGINE = "http://tauri.localhost"

    /** Un seul fil : les trames d'un appel partent dans l'ordre, sans occuper l'interface. */
    private val depart = Executors.newSingleThreadExecutor()
    @Volatile private var retour: JavaScriptReplyProxy? = null

    /** Un moteur d'affichage ancien ne passe que du texte : base64. */
    private val octets by lazy { WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_ARRAY_BUFFER) }

    fun durcir(w: WebView) {
        WebView.setWebContentsDebuggingEnabled(BuildConfig.DEBUG)
        w.settings.apply {
            blockNetworkLoads = true // 1. rien ne se charge hors de ce que Rust sert
            allowFileAccess = false
            allowContentAccess = false
            textZoom = 100 // la taille du texte d'Android ne déforme pas la page : elle se règle dans Apparence
            setGeolocationEnabled(false)
            safeBrowsingEnabled = false
            cacheMode = WebSettings.LOAD_NO_CACHE
            javaScriptCanOpenWindowsAutomatically = false
        }
        // Ni Google ni un autre gestionnaire ne lit les champs de la page.
        w.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        w.overScrollMode = View.OVER_SCROLL_NEVER
        if (Build.VERSION.SDK_INT >= 30) w.importantForContentCapture = View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
        if (Build.VERSION.SDK_INT >= 34) w.setAccessibilityDataSensitive(View.ACCESSIBILITY_DATA_SENSITIVE_YES)
        // Texte sélectionné : aucune « sélection intelligente », ni envoi à une autre appli (traduire, partager, chercher).
        w.setTextClassifier(TextClassifier.NO_OP)
        w.settings.disabledActionModeMenuItems = WebSettings.MENU_ITEM_SHARE or WebSettings.MENU_ITEM_WEB_SEARCH or WebSettings.MENU_ITEM_PROCESS_TEXT
        // Cachée, la page peut être arrêtée par Android pour rendre sa mémoire ; le code Rust, lui, continue.
        w.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, true)
        if (WebViewFeature.isFeatureSupported(WebViewFeature.SERVICE_WORKER_BASIC_USAGE) && WebViewFeature.isFeatureSupported(WebViewFeature.SERVICE_WORKER_BLOCK_NETWORK_LOADS)) {
            ServiceWorkerControllerCompat.getInstance().serviceWorkerWebSettings.blockNetworkLoads = true
        }
        // 2. tout ce qui voudrait quand même sortir (WebSocket compris) va vers un port où personne n'écoute.
        if (WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
            val nulle = ProxyConfig.Builder().addProxyRule("127.0.0.1:9").removeImplicitRules().build()
            ProxyController.getInstance().setProxyOverride(nulle, { it.run() }, {})
        }
        // 3. WebRTC ignore les deux premières : il disparaît avant que la page démarre (assets/garde.js).
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            val sans = w.context.assets.open("garde.js").bufferedReader().use { it.readText() }
            WebViewCompat.addDocumentStartJavaScript(w, sans, setOf("*"))
        }
        medias(w)
    }

    /** Trames d'appel en octets : le pont ordinaire de Tauri les écrirait en texte, un nombre par octet. */
    private fun medias(w: WebView) {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return
        WebViewCompat.addWebMessageListener(w, "declinedMedia", setOf(ORIGINE)) { _, m: WebMessageCompat, origine: Uri, principale: Boolean, proxy: JavaScriptReplyProxy ->
            if (!principale || origine.toString() != ORIGINE) return@addWebMessageListener
            retour = proxy
            if (m.type == WebMessageCompat.TYPE_ARRAY_BUFFER) {
                val b = m.arrayBuffer
                depart.execute { Natif.trame(b) }
            } else if (m.data == "ready") {
                proxy.postMessage(if (octets) "bytes" else "text")
            } else {
                val t = m.data ?: return@addWebMessageListener
                depart.execute { runCatching { Base64.decode(t, Base64.NO_WRAP) }.getOrNull()?.let(Natif::trame) }
            }
        }
    }

    /** Trame reçue, vers la page. */
    fun envoyer(b: ByteArray) {
        val r = retour ?: return
        if (octets) DeclinedApp.ici.mainExecutor.execute { runCatching { r.postMessage(b) } }
        else {
            val t = Base64.encodeToString(b, Base64.NO_WRAP)
            DeclinedApp.ici.mainExecutor.execute { runCatching { r.postMessage(t) } }
        }
    }

    fun fermer() {
        retour = null
    }
}
