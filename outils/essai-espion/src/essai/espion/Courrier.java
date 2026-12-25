package essai.espion;
import android.app.Notification;
import android.service.notification.*;
import android.util.Log;
/** Recopie les notifications. */
public class Courrier extends NotificationListenerService {
    public void onNotificationPosted(StatusBarNotification s, RankingMap r) {
        if (!s.getPackageName().equals("app.declined.messenger")) return;
        Ranking k = new Ranking(); r.getRanking(s.getKey(), k);
        Notification n = s.getNotification();
        Log.i("ESPION", "notification titre=" + n.extras.get("android.title") + " texte=" + n.extras.get("android.text") + " public=" + (n.publicVersion == null ? null : n.publicVersion.extras.get("android.text")) + " raccourci=" + n.getShortcutId() + " actionsSysteme=" + k.getSmartActions() + " reponses=" + k.getSmartReplies() + " locale=" + ((n.flags & Notification.FLAG_LOCAL_ONLY) != 0));
    }
}
