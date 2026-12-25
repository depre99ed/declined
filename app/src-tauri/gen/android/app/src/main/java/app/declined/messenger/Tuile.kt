package app.declined.messenger

import android.service.quicksettings.Tile
import android.service.quicksettings.TileService

/** Réglages rapides : « Verrouiller Declined ». Marche sur l'écran verrouillé, et ne dit jamais si l'appli était ouverte. */
class Tuile : TileService() {
    override fun onStartListening() {
        qsTile?.apply {
            state = Tile.STATE_INACTIVE
            updateTile()
        }
    }

    override fun onClick() = Natif.dire("tout_fermer", "oui" to true)
}
