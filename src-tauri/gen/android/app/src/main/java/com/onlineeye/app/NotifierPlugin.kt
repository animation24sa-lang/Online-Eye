package com.onlineeye.app

import android.annotation.SuppressLint
import android.app.Activity
import android.app.PendingIntent
import android.content.Intent
import android.media.AudioAttributes
import android.media.MediaPlayer
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

@InvokeArg
class NotifyArgs {
  var title: String = ""
  var body: String = ""
  var sound: String? = null
}

@InvokeArg
class BarsArgs {
  var color: String = "#0b0e14"
  var light: Boolean = false
}

/** Called from Rust: shows "X is online" and plays the chosen sound file. */
@TauriPlugin
class NotifierPlugin(private val activity: Activity) : Plugin(activity) {
  private var player: MediaPlayer? = null
  private var nextId = 100

  /** Matches the status/navigation bar area to the current theme. */
  @Command
  fun bars(invoke: Invoke) {
    val args = invoke.parseArgs(BarsArgs::class.java)
    (activity as? MainActivity)?.applyBars(args.color, args.light)
    invoke.resolve()
  }

  @SuppressLint("MissingPermission")
  @Command
  fun notify(invoke: Invoke) {
    val args = invoke.parseArgs(NotifyArgs::class.java)
    val ctx = activity.applicationContext
    TrackerService.ensureChannels(ctx)
    val open = PendingIntent.getActivity(
      ctx, 0,
      Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
      PendingIntent.FLAG_IMMUTABLE
    )
    val n = NotificationCompat.Builder(ctx, TrackerService.CH_ONLINE)
      .setSmallIcon(R.drawable.ic_stat_mask)
      .setContentTitle(args.title)
      .setContentText(args.body)
      .setAutoCancel(true)
      .setSilent(true)
      .setContentIntent(open)
      .setCategory(NotificationCompat.CATEGORY_STATUS)
      .setPriority(NotificationCompat.PRIORITY_HIGH)
      .build()
    try {
      NotificationManagerCompat.from(ctx).notify(nextId++, n)
    } catch (_: Exception) {
    }
    args.sound?.let { play(it) }
    invoke.resolve()
  }

  private fun play(path: String) {
    try {
      player?.release()
      player = MediaPlayer().apply {
        setAudioAttributes(
          AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_NOTIFICATION)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()
        )
        setDataSource(path)
        setOnCompletionListener {
          it.release()
          if (player === it) player = null
        }
        prepare()
        start()
      }
    } catch (_: Exception) {
    }
  }
}
