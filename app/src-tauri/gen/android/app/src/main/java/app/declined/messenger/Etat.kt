package app.declined.messenger

import android.os.SystemClock

/** Où en est l'appli, pour tout le processus. */
object Etat {
    @Volatile var enAppel = false
    @Volatile var devant = false
    @Volatile var fenetre: MainActivity? = null

    /** Accompagne nos propres demandes : une autre appli peut ouvrir la nôtre, pas lui faire décrocher un appel. */
    val jeton: String = java.util.UUID.randomUUID().toString()

    /** Conversation à montrer, et appel à décrocher, demandés par une notification. Lus une fois par la page. */
    @Volatile var salonDemande: String? = null
    @Volatile var appelAccepte: String? = null

    /** Place prise par les barres du système, en pixels de la page. */
    @Volatile var marges = "{\"top\":0,\"right\":0,\"bottom\":0,\"left\":0}"

    /** Protection contre les captures réellement posée sur la fenêtre. */
    @Volatile var protegee = false

    @Volatile private var geste = SystemClock.elapsedRealtime()
    @Volatile private var parti = 0L

    /** Quel allumage du téléphone, et depuis combien de temps (sommeil compris) : l'heure affichée, elle, se change. */
    fun depuisAllumage(c: android.content.Context) = "${android.provider.Settings.Global.getInt(c.contentResolver, android.provider.Settings.Global.BOOT_COUNT, 0)} ${SystemClock.elapsedRealtime()}"

    fun toucher() {
        geste = SystemClock.elapsedRealtime()
    }

    /** Millisecondes depuis le dernier geste, sommeil du téléphone compris. */
    fun inactif() = SystemClock.elapsedRealtime() - geste

    fun entrer() {
        val absence = if (parti == 0L) 0 else SystemClock.elapsedRealtime() - parti
        devant = true
        toucher()
        Natif.dire("devant", "oui" to true, "absence" to absence)
    }

    fun sortir() {
        devant = false
        parti = SystemClock.elapsedRealtime()
        Natif.dire("devant", "oui" to false)
    }
}
