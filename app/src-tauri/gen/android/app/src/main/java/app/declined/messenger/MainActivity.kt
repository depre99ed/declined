package app.declined.messenger

import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.MotionEvent
import android.view.View
import android.webkit.MimeTypeMap
import android.webkit.WebView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File

/** La vraie fenêtre. Son nom d'avant désigne maintenant l'icône bleue (voir le manifeste). */
class Principale : MainActivity()

open class MainActivity : TauriActivity() {
    private var page: WebView? = null

    // ---------------------------------------------------------------- demandes en cours, une de chaque à la fois
    private var choix = 0
    private var place = 0
    private var cliche = 0
    private var suite: (() -> Unit)? = null

    private val fichiers = registerForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { rendre(it) }
    private val fichier = registerForActivityResult(ActivityResultContracts.OpenDocument()) { rendre(listOfNotNull(it)) }
    private val images = registerForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(10)) { rendre(it) }
    private val image = registerForActivityResult(PickVisualMedia()) { rendre(listOfNotNull(it)) }
    private val ou = registerForActivityResult(object : ActivityResultContracts.CreateDocument("application/octet-stream") {
        override fun createIntent(context: android.content.Context, input: String): Intent {
            val genre = MimeTypeMap.getSingleton().getMimeTypeFromExtension(input.substringAfterLast('.', "").lowercase())
            return super.createIntent(context, input).apply { if (genre != null) type = genre }
        }
    }) { u ->
        val id = place.also { place = 0 }
        if (id != 0) Natif.repondre(id, u?.let { Documents.prendre(it) })
    }
    private val appareil = registerForActivityResult(ActivityResultContracts.TakePicture()) { prise ->
        val id = cliche.also { cliche = 0 }
        val f = File(cacheDir, "photo/photo.jpg")
        if (!prise) f.delete()
        if (id != 0) Natif.repondre(id, if (prise && f.length() > 0) f.path else null)
    }
    private val autorisation = registerForActivityResult(ActivityResultContracts.RequestPermission()) { continuer() }
    private var projection: ((Int, Intent?) -> Unit)? = null
    private val filmer = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r -> projection.also { projection = null }?.invoke(r.resultCode, r.data) }
    private val reglage = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { continuer() }

    override fun onCreate(savedInstanceState: Bundle?) {
        Natif.contexte(applicationContext, false) // Tauri donne le sien à partir d'ici
        Etat.fenetre = this
        Fenetre.proteger(this)
        // Toujours sombre : l'heure et les icônes du système en clair, quel que soit le thème du téléphone.
        val sombre = SystemBarStyle.dark(Color.TRANSPARENT)
        enableEdgeToEdge(sombre, sombre)
        lire(intent)
        super.onCreate(savedInstanceState)
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() = retour()
        })
    }

    /** Retour : la page ferme ce qu'elle a d'ouvert. Rien à fermer : l'appli passe derrière, sans se détruire. */
    private fun retour() {
        val p = page ?: return run { moveTaskToBack(true) }
        p.evaluateJavascript("!!(window.__declinedBack && window.__declinedBack())") { if (it != "true") moveTaskToBack(true) }
    }

    override fun onWebViewCreate(webView: WebView) {
        page = webView
        suivreLesMarges(webView)
        Page.durcir(webView)
    }

    /**
     * Barres du système et encoche : la page dessine dessous et laisse la place elle-même (`util/insets.ts`).
     * Clavier : la page rétrécit d'autant, ce que toutes les versions du moteur d'affichage comprennent.
     */
    private fun suivreLesMarges(w: WebView) {
        val d = resources.displayMetrics.density
        ViewCompat.setOnApplyWindowInsetsListener(w) { v, i ->
            val b = i.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val clavier = i.getInsets(WindowInsetsCompat.Type.ime()).bottom
            (v.parent as? View)?.setPadding(0, 0, 0, clavier)
            fun px(n: Int) = Math.round(n / d)
            val bas = if (clavier > 0) 0 else px(b.bottom)
            Etat.marges = "{\"top\":${px(b.top)},\"right\":${px(b.right)},\"bottom\":$bas,\"left\":${px(b.left)}}"
            w.evaluateJavascript("window.__declinedInsets && window.__declinedInsets(${Etat.marges})", null)
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.requestApplyInsets(w)
    }

    /** Taille du texte ou de l'affichage changée pendant que l'appli tourne : le zoom du texte reste à 100. */
    override fun onConfigurationChanged(c: android.content.res.Configuration) {
        super.onConfigurationChanged(c)
        page?.settings?.textZoom = 100
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        lire(intent)
        Natif.dire("demande", "oui" to true)
    }

    /** Touché sur une notification : la page le lira par `phone_state`. */
    private fun lire(i: Intent) {
        if (i.getStringExtra("jeton") != Etat.jeton) return
        i.getStringExtra("salon")?.takeIf { it.isNotEmpty() }?.let { Etat.salonDemande = it }
        i.getStringExtra("repondre")?.let {
            Etat.appelAccepte = it
            Sonnerie.fin(this) // la personne a répondu : plus de sonnerie, même si une question la précède
        }
        i.removeExtra("salon")
        i.removeExtra("repondre")
    }

    override fun onStart() {
        super.onStart()
        page?.resumeTimers()
        Etat.entrer()
        Veille.suivre(this)
        if (Build.VERSION.SDK_INT >= 35) Enregistrement.suivre(this)
        Avis.effacer(this)
    }

    override fun onStop() {
        super.onStop()
        if (Build.VERSION.SDK_INT >= 35) Enregistrement.oublier(this)
        Etat.sortir()
        Icones.appliquer(this)
        // Plus aucune minuterie dans la page cachée. En appel, elle porte le son : elle continue.
        if (!Etat.enAppel) page?.pauseTimers()
    }

    override fun onDestroy() {
        if (Etat.fenetre === this) {
            Etat.fenetre = null
            Page.fermer()
            raccrocher()
        }
        for (id in listOf(choix, place, cliche)) if (id != 0) Natif.repondre(id, null)
        projection.also { projection = null }?.invoke(RESULT_CANCELED, null) // sinon la demande resterait en suspens
        continuer()
        super.onDestroy()
    }

    override fun dispatchTouchEvent(e: MotionEvent): Boolean {
        Etat.toucher()
        return super.dispatchTouchEvent(e)
    }

    override fun dispatchKeyEvent(e: android.view.KeyEvent): Boolean {
        Etat.toucher()
        return super.dispatchKeyEvent(e)
    }

    // ---------------------------------------------------------------- fichiers

    fun choisir(id: Int, plusieurs: Boolean, photos: Boolean, videos: Boolean) {
        if (choix != 0) Natif.repondre(choix, null)
        choix = id
        lancer({ choix = 0; Natif.repondre(id, null) }) {
            if (photos) {
                val d = PickVisualMediaRequest(if (videos) PickVisualMedia.ImageAndVideo else PickVisualMedia.ImageOnly)
                if (plusieurs) images.launch(d) else image.launch(d)
            } else if (plusieurs) fichiers.launch(arrayOf("*/*")) else fichier.launch(arrayOf("*/*"))
        }
    }

    /** L'appareil photo du téléphone écrit dans notre cache privé ; le code Rust lit le fichier puis l'efface. */
    fun photographier(id: Int) {
        permission(android.Manifest.permission.CAMERA) {
            if (checkSelfPermission(android.Manifest.permission.CAMERA) != android.content.pm.PackageManager.PERMISSION_GRANTED) return@permission Natif.repondre(id, null)
            if (cliche != 0) Natif.repondre(cliche, null)
            cliche = id
            val f = File(cacheDir, "photo/photo.jpg")
            f.parentFile?.mkdirs()
            f.delete()
            lancer({ cliche = 0; Natif.repondre(id, null) }) { appareil.launch(FileProvider.getUriForFile(this, "$packageName.photo", f)) }
        }
    }

    fun enregistrer(id: Int, nom: String) {
        if (place != 0) Natif.repondre(place, null)
        place = id
        lancer({ place = 0; Natif.repondre(id, null) }) { ou.launch(nom) }
    }

    private fun rendre(l: List<Uri>) {
        val id = choix.also { choix = 0 }
        if (id == 0) return
        val (bons, autres) = l.partition(Documents::lisible)
        if (autres.isNotEmpty()) Toast.makeText(this, "Fichier resté dans le nuage : télécharge-le d'abord sur ton téléphone.", Toast.LENGTH_LONG).show()
        Natif.repondre(id, bons.map { Documents.prendre(it) }.enJson())
    }

    // ---------------------------------------------------------------- autorisations

    fun permission(p: String, fini: () -> Unit) {
        suite = fini
        lancer({ continuer() }) { autorisation.launch(p) }
    }

    /** Demande d'Android avant de filmer l'écran. */
    fun ecran(i: Intent, fini: (Int, Intent?) -> Unit) {
        projection = fini
        lancer({ projection.also { projection = null }?.invoke(RESULT_CANCELED, null) }) { filmer.launch(i) }
    }

    fun reglage(i: Intent, fini: () -> Unit) {
        suite = fini
        lancer({ continuer() }) { reglage.launch(i) }
    }

    private fun continuer() {
        suite.also { suite = null }?.invoke()
    }

    /** Un téléphone sans l'écran demandé répond « annulé » au lieu de planter. */
    private fun lancer(sinon: () -> Unit, f: () -> Unit) = try {
        f()
    } catch (_: android.content.ActivityNotFoundException) {
        sinon()
    }

    fun oublierPage() {
        page?.clearCache(true)
        page?.clearFormData()
    }

    /** La page portait le micro et le son : sans elle, « Appel en cours » resterait affiché pour rien. */
    private fun raccrocher() {
        if (Etat.enAppel) Natif.dire("raccrocher", "oui" to true)
    }

    /** Android a arrêté la page (mémoire). Le cœur, lui, tourne toujours : la fenêtre se refait. */
    fun pagePerdue() {
        page = null
        Ecran.arreter(false) // plus aucun bouton pour l'arrêter
        raccrocher()
        if (Etat.devant) recreate() else finish()
    }
}
