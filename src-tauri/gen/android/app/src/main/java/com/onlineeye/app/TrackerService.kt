package com.onlineeye.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat

/**
 * Foreground service with a quiet ongoing notification. It does no work itself:
 * it keeps the app process (where the Rust tracker runs) alive and awake.
 */
class TrackerService : Service() {
  private var wakeLock: PowerManager.WakeLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (intent?.action == ACTION_EXIT) {
      stopForeground(STOP_FOREGROUND_REMOVE)
      stopSelf()
      android.os.Process.killProcess(android.os.Process.myPid())
      return START_NOT_STICKY
    }
    ensureChannels(this)
    val open = PendingIntent.getActivity(
      this, 0,
      Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
      PendingIntent.FLAG_IMMUTABLE
    )
    val exit = PendingIntent.getService(
      this, 1,
      Intent(this, TrackerService::class.java).setAction(ACTION_EXIT),
      PendingIntent.FLAG_IMMUTABLE
    )
    val n = NotificationCompat.Builder(this, CH_SERVICE)
      .setSmallIcon(R.drawable.ic_stat_mask)
      .setContentTitle("Online Eye наблюдает")
      .setContentText("Журнал записывается в фоне")
      .setOngoing(true)
      .setShowWhen(false)
      .setContentIntent(open)
      .addAction(0, "Выход", exit)
      .setPriority(NotificationCompat.PRIORITY_MIN)
      .build()
    if (Build.VERSION.SDK_INT >= 34) {
      startForeground(NOTIFICATION_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
    } else {
      startForeground(NOTIFICATION_ID, n)
    }
    if (wakeLock == null) {
      val pm = getSystemService(POWER_SERVICE) as PowerManager
      wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "OnlineEye::tracker").apply {
        setReferenceCounted(false)
        acquire()
      }
    }
    // Without the activity the Rust side is not loaded, so do not restart alone.
    return START_NOT_STICKY
  }

  override fun onDestroy() {
    wakeLock?.let { if (it.isHeld) it.release() }
    wakeLock = null
    super.onDestroy()
  }

  companion object {
    const val CH_SERVICE = "tracker"
    const val CH_ONLINE = "online_v1"
    private const val NOTIFICATION_ID = 7
    private const val ACTION_EXIT = "com.onlineeye.app.EXIT"

    fun start(ctx: Context) {
      try {
        ContextCompat.startForegroundService(ctx, Intent(ctx, TrackerService::class.java))
      } catch (_: Exception) {
      }
    }

    fun ensureChannels(ctx: Context) {
      if (Build.VERSION.SDK_INT < 26) return
      val nm = ctx.getSystemService(NotificationManager::class.java)
      nm.createNotificationChannel(
        NotificationChannel(CH_SERVICE, "Фоновая работа", NotificationManager.IMPORTANCE_MIN).apply {
          setShowBadge(false)
        }
      )
      nm.createNotificationChannel(
        NotificationChannel(CH_ONLINE, "Кто-то появился в сети", NotificationManager.IMPORTANCE_HIGH).apply {
          // The app plays its own (custom) sound.
          setSound(null, null)
          enableVibration(true)
        }
      )
    }
  }
}
