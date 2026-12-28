package app.declined.messenger

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/**
 * Pont avec le code Rust (`src/android/pont.rs`). Les fonctions `external` y sont écrites ; les autres sont
 * appelées par lui, depuis n'importe quel fil. Rien de ce qui passe ici n'est écrit dans le journal d'Android.
 */
object Natif {
    init {
        System.loadLibrary("declined_app_lib")
    }

    @JvmStatic external fun preparer(dossier: String, programmes: String)
    @JvmStatic external fun dire(quoi: String, json: String)
    @JvmStatic external fun trame(octets: ByteArray)
    @JvmStatic external fun contexte(c: Context, oui: Boolean)

    fun dire(quoi: String, vararg v: Pair<String, Any?>) = dire(quoi, JSONObject(mapOf(*v)).toString())

    fun repondre(id: Int, valeur: Any?) = dire("reponse", "id" to id, "valeur" to (valeur ?: JSONObject.NULL))

    @JvmStatic
    fun appeler(quoi: String, json: String): String? {
        val a = if (json == "null") JSONObject() else JSONObject(json)
        val app = DeclinedApp.ici
        return when (quoi) {
            "inactif" -> Etat.inactif().toString()
            "marges" -> Etat.marges
            "protegee" -> Etat.protegee.toString()
            "notifier" -> fait { Avis.message(app, a.getString("titre"), a.getString("texte"), a.getString("salon"), a.getBoolean("vibre")) }
            "effacer_notifications" -> fait { Avis.effacer(app) }
            "copier" -> if (Copie.copier(app, a.getString("texte"), a.getBoolean("garde"))) "ok" else null
            "vider_copie" -> fait { Copie.vider(app) }
            "ouvrir_lien" -> if (Liens.ouvrir(app, a.getString("url"))) "ok" else "non"
            "demarrage" -> fait { Demarrage.regler(app, a.getBoolean("oui")) }
            "service" -> fait { Liaison.regler(app, a.getBoolean("oui"), a.getBoolean("ouverte")) }
            "a_ouvrir" -> fait { Avis.aOuvrir(app) }
            "sonnerie" -> fait { Sonnerie.debut(app, a.getString("salon"), a.getString("nom"), a.getBoolean("devant"), a.getBoolean("vibre")) }
            "vibrer" -> fait { Vibrations.geste(a.getString("force")) }
            "sonnerie_fin" -> fait { Sonnerie.fin(app, a.optString("salon").ifEmpty { null }) }
            "appel" -> fait { Appel.regler(app, a.getBoolean("oui")) }
            "ecran" -> avecFenetre(a) { Ecran.demander(it, a) }
            "ecran_regler" -> fait { Ecran.regler(a) }
            "ecran_arreter" -> fait { Ecran.arreter(false) }
            "sorties" -> Son.sorties(app).toString()
            "sortie" -> if (Son.choisir(app, a.getInt("numero"))) "ok" else "non"
            "telephone" -> Autorisations.etat(app).toString()
            "veiller" -> fait { Veille.suivre(app) }
            "veille" -> Veille.etat(app).toString()
            "autoriser" -> avecFenetre(a) { Autorisations.demander(it, a.getString("quoi"), a.getInt("id")) }
            "choisir" -> avecFenetre(a) { it.choisir(a.getInt("id"), a.getBoolean("plusieurs"), a.getBoolean("images"), a.optBoolean("videos")) }
            "photo" -> avecFenetre(a) { it.photographier(a.getInt("id")) }
            "enregistrer" -> avecFenetre(a) { it.enregistrer(a.getInt("id"), a.getString("nom")) }
            "installer" -> avecFenetre(a) { MiseAJour.installer(it, a.getString("chemin"), a.getInt("id")) }
            "oublier" -> fait { Oubli.tout(app) }
            "oublier_cle" -> fait { Coffre.oublier(); Avis.effacer(app) }
            "icone" -> Icones.choisir(app, a.getString("nom"))
            "mourir" -> fait { Oubli.mourir() }
            "eveil" -> fait { Oubli.finir(app) }
            "depuis" -> Etat.depuisAllumage(app)
            else -> null
        }
    }

    /** Coffre du matériel : `null` si la personne ou Android refuse. */
    @JvmStatic
    fun coffre(sceller: Boolean, empreinte: Boolean, octets: ByteArray): ByteArray? =
        try {
            if (sceller) Coffre.sceller(empreinte, octets) else Coffre.ouvrir(empreinte, octets)
        } catch (_: Exception) {
            null
        }

    @JvmStatic
    fun ouvrir(numero: Int, ecrire: Boolean): Int = Documents.ouvrir(numero, ecrire)

    @JvmStatic
    fun image(numero: Int, cote: Int): ByteArray? = Documents.image(numero, cote)

    @JvmStatic
    fun media(octets: ByteArray) = Page.envoyer(octets)

    private fun fait(f: () -> Unit): String {
        f()
        return "ok"
    }

    /** Demande qui a besoin d'une fenêtre à l'écran ; sans elle, la réponse est « annulé ». */
    private fun avecFenetre(a: JSONObject, f: (MainActivity) -> Unit): String {
        val w = Etat.fenetre
        if (w == null) repondre(a.getInt("id"), null) else w.runOnUiThread { f(w) }
        return "ok"
    }
}

fun List<String>.enJson() = JSONArray(this)
