package app.declined.messenger

import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.view.WindowManager
import android.widget.TextView
import java.lang.ref.WeakReference

/**
 * Écran d'appel entrant, par-dessus l'écran verrouillé. À part de l'appli : montrer celle-ci avant le déverrouillage du
 * téléphone montrerait aussi les conversations. Répondre demande donc de déverrouiller, refuser non.
 */
class AppelActivity : Activity() {
    companion object {
        private var ouverte: WeakReference<AppelActivity>? = null

        fun intention(c: Context, salon: String, nom: String): Intent =
            Intent(c, AppelActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_USER_ACTION).putExtra("salon", salon).putExtra("nom", nom)

        fun fermer() {
            ouverte?.get()?.let { it.runOnUiThread { it.finish() } }
        }
    }

    /** Même écran quelle que soit la taille du texte d'Android. */
    override fun attachBaseContext(base: Context) =
        super.attachBaseContext(base.createConfigurationContext(android.content.res.Configuration(base.resources.configuration).apply { fontScale = 1f }))

    override fun onCreate(etat: Bundle?) {
        super.onCreate(etat)
        ouverte = WeakReference(this)
        setShowWhenLocked(true)
        setTurnScreenOn(true)
        Fenetre.proteger(this)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        setContentView(R.layout.appel)
        afficher(intent)
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        setIntent(i)
        afficher(i)
    }

    private fun afficher(i: Intent) {
        val salon = i.getStringExtra("salon") ?: return finish()
        findViewById<TextView>(R.id.nom).text = i.getStringExtra("nom")
        findViewById<android.view.View>(R.id.refuser).setOnClickListener {
            Sonnerie.fin(this)
            Natif.dire("refuser", "salon" to salon)
            finish()
        }
        findViewById<android.view.View>(R.id.repondre).setOnClickListener {
            val ouvrir = {
                startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP).putExtra("repondre", salon).putExtra("jeton", Etat.jeton))
                finish()
            }
            val k = getSystemService(KeyguardManager::class.java)
            if (!k.isKeyguardLocked) ouvrir()
            else k.requestDismissKeyguard(this, object : KeyguardManager.KeyguardDismissCallback() {
                override fun onDismissSucceeded() = ouvrir()
            })
        }
    }

    override fun onDestroy() {
        if (ouverte?.get() === this) ouverte = null
        super.onDestroy()
    }
}
