package app.declined.messenger

import android.content.Context
import android.content.Intent
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface
import java.nio.ByteBuffer

/**
 * Partage de l'écran du téléphone pendant un appel. La puce vidéo filme et compresse ; les images vont droit au code
 * Rust, qui les chiffre, sans passer par la page. Android demande l'accord à chaque fois, et le montre tant que ça dure.
 *
 * Chaque partage a son propre objet : la fin d'un ancien, même tardive, ne touche jamais au suivant.
 *
 * Personne ne regarde : la surface est retirée, Android ne dessine plus rien pour nous et la puce dort.
 */
object Ecran {
    /** Réglage voulu par la page. `cadre` : couché, tourné si l'écran est debout. */
    private class Voulu(val large: Int, val haut: Int, val ips: Int, val debit: Int)

    private const val ATTENTE = 10_000L
    @Volatile private var actuel: Partage? = null

    /** Partage en cours ou demandé : le service d'appel doit l'annoncer à Android. */
    val actif get() = actuel != null

    private fun lire(a: org.json.JSONObject) = Voulu(a.getInt("large"), a.getInt("haut"), a.getInt("ips"), a.getInt("debit"))

    private fun taillePhysique(c: Context): Triple<Int, Int, Int> {
        val m = android.util.DisplayMetrics()
        @Suppress("DEPRECATION")
        c.getSystemService(DisplayManager::class.java).getDisplay(android.view.Display.DEFAULT_DISPLAY).getRealMetrics(m)
        return Triple(m.widthPixels, m.heightPixels, m.densityDpi)
    }

    /** `id` : la page attend de savoir si la personne accepte. */
    fun demander(w: MainActivity, a: org.json.JSONObject) {
        val id = a.getInt("id")
        if (!Etat.enAppel || actif) return Natif.repondre(id, false)
        val v = lire(a)
        val ecart = a.getLong("maintenant") - System.nanoTime() / 1000
        val m = w.getSystemService(MediaProjectionManager::class.java)
        // Tout l'écran : partager une seule appli laisserait croire que les autres ne sont jamais montrées.
        val i = if (Build.VERSION.SDK_INT >= 34) m.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay()) else m.createScreenCaptureIntent()
        w.ecran(i) { code, donnees ->
            if (code != android.app.Activity.RESULT_OK || donnees == null || !Etat.enAppel || actif) return@ecran Natif.repondre(id, false)
            val c = w.applicationContext
            val p = Partage(c, id, donnees, v, ecart)
            actuel = p
            Avis.masquer(w, true) // les noms et les messages ne passent pas à l'image
            Sonnerie.masquer(w)
            // La suite dans `pret` : Android exige d'abord le service. S'il refuse de le lancer, ou ne le lance jamais,
            // la page doit l'apprendre : elle attend, et aucun autre partage ne serait possible.
            if (!Appel.lancer(w)) return@ecran p.finir(false)
            Handler(android.os.Looper.getMainLooper()).postDelayed({ if (p.enAttente) p.finir(false) }, ATTENTE)
        }
    }

    /** Le service d'appel vient d'annoncer le partage. */
    fun pret(admis: Boolean) = actuel?.demarrer(admis)

    /** Débit, définition, spectateurs : la page suit la liaison et décide. */
    fun regler(a: org.json.JSONObject) = actuel?.regler(lire(a), a.getBoolean("regarde"), a.getBoolean("cle"))

    /** Le téléphone vient d'être tourné. */
    fun tourner() = actuel?.tourner()

    /** `seul` : personne ne l'a demandé dans l'appli (arrêté depuis la barre d'Android, écran verrouillé, panne). */
    fun arreter(seul: Boolean) = actuel?.finir(seul)

    private class Partage(val c: Context, private var reponse: Int, private var accord: Intent?, private var voulu: Voulu, val ecart: Long) {
        private var fini = false
        private var regarde = false
        private var projection: MediaProjection? = null
        private var ecran: VirtualDisplay? = null
        private var codec: MediaCodec? = null
        private var entree: Surface? = null
        private var fil: HandlerThread? = null
        private var main: Handler? = null
        private var taille = Pair(0, 0)
        private var entete = ByteArray(0)
        private var numero = (0..0xffff).random()
        private var pannes = 0

        val enAttente @Synchronized get() = reponse != 0

        /** Une seule réponse par demande. */
        @Synchronized
        private fun repondre(oui: Boolean) {
            val id = reponse
            reponse = 0
            if (id != 0) Natif.repondre(id, oui)
        }

        @Synchronized
        fun demarrer(admis: Boolean) {
            val i = accord ?: return
            accord = null
            if (fini) return
            try {
                check(admis)
                val f = HandlerThread("declined-ecran").apply { start() }
                fil = f
                val h = Handler(f.looper)
                main = h
                val p = c.getSystemService(MediaProjectionManager::class.java).getMediaProjection(android.app.Activity.RESULT_OK, i)!!
                projection = p
                p.registerCallback(object : MediaProjection.Callback() {
                    override fun onStop() = finir(true)
                }, h)
                h.post {
                    if (arrete()) return@post
                    try {
                        fabriquer()
                        repondre(true)
                    } catch (_: Exception) {
                        finir(false)
                    }
                }
            } catch (_: Exception) {
                finir(false)
            }
        }

        @Synchronized
        private fun arrete() = fini

        /** Sur le fil du partage. Un encodeur neuf à la taille voulue ; l'écran virtuel, unique, change de surface. */
        private fun fabriquer() {
            val (pw, ph, dpi) = taillePhysique(c)
            val debout = ph > pw
            val (mw, mh) = if (debout) Pair(voulu.haut, voulu.large) else Pair(voulu.large, voulu.haut)
            val k = minOf(1.0, mw / pw.toDouble(), mh / ph.toDouble())
            // Multiples de 16 : toutes les puces les acceptent.
            val l = maxOf(16, (pw * k / 16).toInt() * 16)
            val h = maxOf(16, (ph * k / 16).toInt() * 16)
            val f = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, l, h).apply {
                setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
                setInteger(MediaFormat.KEY_BIT_RATE, voulu.debit)
                setInteger(MediaFormat.KEY_FRAME_RATE, voulu.ips)
                setFloat(MediaFormat.KEY_MAX_FPS_TO_ENCODER, voulu.ips.toFloat())
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 3600) // les images clés, lourdes, seulement sur demande
                setLong(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER, 1_000_000) // écran immobile : une image par seconde
                setInteger(MediaFormat.KEY_PRIORITY, 0)
                setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
            }
            defaire()
            val m = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
            codec = m
            m.setCallback(Sortie(), main)
            m.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            val s = m.createInputSurface()
            entree = s
            taille = Pair(l, h)
            m.start()
            val e = ecran
            if (e == null) {
                ecran = projection!!.createVirtualDisplay("declined", l, h, dpi, DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, if (regarde) s else null, null, null)
            } else {
                e.resize(l, h, dpi)
                e.surface = if (regarde) s else null
            }
        }

        private fun defaire() {
            ecran?.surface = null
            codec?.let { m ->
                runCatching { m.stop() }
                runCatching { m.release() }
            }
            codec = null
            entree?.release()
            entree = null
            entete = ByteArray(0)
        }

        private inner class Sortie : MediaCodec.Callback() {
            override fun onInputBufferAvailable(m: MediaCodec, i: Int) {}
            override fun onOutputFormatChanged(m: MediaCodec, f: MediaFormat) {}

            override fun onError(m: MediaCodec, e: MediaCodec.CodecException) {
                if (m !== codec) return
                // La puce peut décrocher quand un jeu se lance : on recommence, puis on le dit.
                if (++pannes > 5) return finir(true)
                main?.postDelayed({ if (!arrete() && projection != null) runCatching { fabriquer() }.onFailure { finir(true) } }, 500)
            }

            override fun onOutputBufferAvailable(m: MediaCodec, i: Int, b: MediaCodec.BufferInfo) {
                if (m !== codec) return
                try {
                    val o = m.getOutputBuffer(i) ?: return
                    o.position(b.offset).limit(b.offset + b.size)
                    if (b.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) entete = ByteArray(b.size).also { o.get(it) }
                    else if (b.size > 0) envoyer(o, b)
                } finally {
                    runCatching { m.releaseOutputBuffer(i, false) }
                }
            }
        }

        /** Le format est celui de `frame.ts` : trame (type 2, l'écran), puis charge utile vidéo. */
        private fun envoyer(image: ByteBuffer, b: MediaCodec.BufferInfo) {
            if (arrete()) return
            val cle = b.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
            val nom = if (cle) nomDuCodec(entete) else null
            if (cle && nom == null) return
            val t = ByteBuffer.allocate(10 + 3 + (if (cle) 5 + 1 + nom!!.size + 2 + entete.size else 0) + b.size)
            t.put(2).put(if (cle) 1 else 0).putLong(maxOf(0L, b.presentationTimeUs + ecart))
            t.put((1 shl 4 or (if (cle) 1 else 0)).toByte()).putShort(numero.toShort())
            if (cle) t.putShort(taille.first.toShort()).putShort(taille.second.toShort()).put(voulu.ips.toByte()).put(nom!!.size.toByte()).put(nom).putShort(0).put(entete)
            t.put(image)
            numero = (numero + 1) and 0xffff
            pannes = 0
            Natif.trame(t.array())
        }

        /** « avc1.PPCCNN », lu dans l'en-tête H.264 : profil, contraintes et niveau suivent l'octet 0x67. */
        private fun nomDuCodec(e: ByteArray): ByteArray? {
            for (i in 0 until e.size - 6) {
                if (e[i].toInt() == 0 && e[i + 1].toInt() == 0 && e[i + 2].toInt() == 1 && e[i + 3].toInt() and 0x1f == 7) return "avc1.%02X%02X%02X".format(e[i + 4], e[i + 5], e[i + 6]).toByteArray()
            }
            return null
        }

        fun regler(v: Voulu, vu: Boolean, cle: Boolean) {
            main?.post {
                if (arrete()) return@post
                val avant = voulu
                val voyait = regarde
                voulu = v
                regarde = vu
                runCatching {
                    if (v.large != avant.large || v.haut != avant.haut || v.ips != avant.ips) return@runCatching fabriquer()
                    if (v.debit != avant.debit) codec?.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, v.debit) })
                    if (regarde != voyait) ecran?.surface = if (regarde) entree else null
                    if (cle || regarde && !voyait) codec?.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
                }.onFailure { finir(true) }
            }
        }

        fun tourner() {
            main?.post {
                if (arrete()) return@post
                val (pw, ph) = taillePhysique(c)
                if (codec != null && (ph > pw) != (taille.second > taille.first)) runCatching { fabriquer() }.onFailure { finir(true) }
            }
        }

        fun finir(seul: Boolean) {
            synchronized(this) {
                repondre(false)
                if (fini) return
                fini = true
                accord = null
            }
            val f = fil
            val ranger = Runnable {
                defaire()
                ecran?.release()
                ecran = null
                projection?.let { runCatching { it.stop() } }
                projection = null
                f?.quitSafely()
            }
            if (main?.post(ranger) != true) ranger.run()
            if (actuel !== this) return
            actuel = null
            Appel.lancer(c) // le service ne dit plus qu'il partage l'écran
            if (!c.getSystemService(android.app.KeyguardManager::class.java).isKeyguardLocked) Avis.masquer(c, false)
            if (seul) Natif.dire("ecran_fini", "oui" to true)
        }
    }
}
