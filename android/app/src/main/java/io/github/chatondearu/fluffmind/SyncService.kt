package io.github.chatondearu.fluffmind

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/** A `shortService` may run about 3 minutes (API 34): ours ends before, on every version. */
private const val LIMIT_MS = 170_000L

/** The longest a run waits for the page's saves: past a relayed save's own deadlines. */
const val SAVE_WAIT_MS = 60_000L

/**
 * Keeps the process working after the app is left (card android-6): waits for the page's saves,
 * then for a run of every sync target, and stops. A run cut by the limit goes on as long as
 * Android lets the process live, and a later one finishes it.
 */
class SyncService : Service() {
    companion object {
        /** Counted down once the page has saved: the run starts then. */
        @Volatile
        var pageSaved: CountDownLatch? = null
    }

    private val main = Handler(Looper.getMainLooper())
    private val expire = Runnable { expired() }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        foreground()
        // Each leave has the whole limit again: the app was on screen in between.
        main.removeCallbacks(expire)
        main.postDelayed(expire, LIMIT_MS)
        val saved = pageSaved
        thread {
            saved?.await(SAVE_WAIT_MS, TimeUnit.MILLISECONDS)
            Native.leave()
            // Stops only if no later leave started meanwhile.
            main.post { stopSelf(startId) }
        }
        return START_NOT_STICKY
    }

    /** The system's own limit (API 34): an app that does not stop then is an ANR. */
    override fun onTimeout(startId: Int) = expired()

    private fun expired() {
        Log.i("fluffmind", "leave: time limit")
        stopSelf()
    }

    override fun onDestroy() {
        main.removeCallbacks(expire)
        super.onDestroy()
    }

    /** Without the notification permission (never asked), Android 13+ shows it nowhere else than
     * in the list of running apps. */
    private fun foreground() {
        val channel = NotificationChannel("sync", getString(R.string.sync_channel), NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        val notification = Notification.Builder(this, channel.id)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setContentTitle(getString(R.string.syncing))
            .build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE)
        } else {
            startForeground(1, notification)
        }
    }
}
