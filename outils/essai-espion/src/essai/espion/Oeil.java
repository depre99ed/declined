package essai.espion;
import android.accessibilityservice.AccessibilityService;
import android.util.Log;
import android.view.accessibility.*;
import java.util.*;
/** Lit tout ce qui s'affiche dans Declined. */
public class Oeil extends AccessibilityService {
    static final String T = "ESPION";
    public void onServiceConnected() { Log.i(T, getClass().getSimpleName() + " branche"); }
    public void onInterrupt() {}
    /** Declined, et les autres applis comme temoins : si l'espion ne voyait rien nulle part, l'essai ne prouverait rien. */
    static boolean vise(CharSequence p) { return p != null && !"com.android.systemui".contentEquals(p); }
    public void onAccessibilityEvent(AccessibilityEvent e) {
        if (!vise(e.getPackageName())) return;
        Log.i(T, getClass().getSimpleName() + " evenement " + AccessibilityEvent.eventTypeToString(e.getEventType()) + " " + e.getText());
        List<String> l = new ArrayList<>();
        lire(getRootInActiveWindow(), l, 0);
        if (l.isEmpty()) for (AccessibilityWindowInfo w : getWindows()) lire(w.getRoot(), l, 0);
        Log.i(T, getClass().getSimpleName() + " ecran de " + e.getPackageName() + " " + l.size() + " textes : " + String.join(" | ", l));
    }
    void lire(AccessibilityNodeInfo n, List<String> l, int p) {
        if (n == null || p > 60 || l.size() > 400) return;
        if (vise(n.getPackageName())) {
            if (n.getText() != null && n.getText().length() > 0) l.add(n.getText().toString());
            else if (n.getContentDescription() != null) l.add("[" + n.getContentDescription() + "]");
        }
        for (int i = 0; i < n.getChildCount(); i++) lire(n.getChild(i), l, p + 1);
    }
}
