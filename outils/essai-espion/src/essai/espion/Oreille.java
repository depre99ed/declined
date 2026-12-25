package essai.espion;
import android.app.*;
import android.content.*;
import android.media.*;
import android.media.projection.*;
import android.os.*;
import android.util.Log;
/** Enregistre le son que jouent les autres applis, 12 s. */
public class Oreille extends Service {
    public IBinder onBind(Intent i) { return null; }
    public int onStartCommand(Intent i, int f, int id) {
        getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel("x", "x", 2));
        startForeground(1, new Notification.Builder(this, "x").setSmallIcon(android.R.drawable.ic_btn_speak_now).build());
        MediaProjection p = getSystemService(MediaProjectionManager.class).getMediaProjection(-1, (Intent) i.getParcelableExtra("accord"));
        p.registerCallback(new MediaProjection.Callback() {}, new Handler(Looper.getMainLooper()));
        AudioPlaybackCaptureConfiguration c = new AudioPlaybackCaptureConfiguration.Builder(p).addMatchingUsage(AudioAttributes.USAGE_MEDIA).addMatchingUsage(AudioAttributes.USAGE_GAME).addMatchingUsage(AudioAttributes.USAGE_UNKNOWN).build();
        AudioRecord r = new AudioRecord.Builder().setAudioFormat(new AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(44100).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build()).setAudioPlaybackCaptureConfig(c).build();
        r.startRecording();
        new Thread(() -> {
            short[] b = new short[4410]; int pic = 0; long fin = SystemClock.elapsedRealtime() + 12000;
            while (SystemClock.elapsedRealtime() < fin) { int n = r.read(b, 0, b.length); for (int j = 0; j < n; j++) pic = Math.max(pic, Math.abs(b[j])); }
            Log.i("ESPION", "son capte, niveau le plus fort : " + pic); r.release(); p.stop(); stopSelf();
        }).start();
        return START_NOT_STICKY;
    }
}
