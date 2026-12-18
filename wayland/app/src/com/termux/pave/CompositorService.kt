package com.termux.pave

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Handler
import android.os.IBinder
import android.os.Looper

/**
 * Hosts the compositor so Android does not kill it when the activity is in the background: a foreground service with a
 * persistent notification (with a Stop action). The activity only attaches and detaches its window.
 */
class CompositorService : Service() {
    override fun onCreate() {
        super.onCreate()
        instance = this
        val nm = getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(NotificationChannel(CHANNEL, "Wayland compositor", NotificationManager.IMPORTANCE_LOW))
        startForeground(ID, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        ClipboardBridge.init(this)
        Compositor.start(this)
        // the desktop session of the config (autostart=on) starts in Termux without anybody typing a command
        TermuxBridge.autostart(this)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) shutDown()
        return START_NOT_STICKY
    }

    private fun shutDown() {
        // Stop closes the app: a screen left in front would start the compositor again
        MainActivity.instance?.finishAndRemoveTask()
        Native.stop()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        if (instance === this) instance = null
        Native.stop()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun notification(): Notification {
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val stop = PendingIntent.getService(this, 1, Intent(this, CompositorService::class.java).setAction(ACTION_STOP), PendingIntent.FLAG_IMMUTABLE)
        val keyboard = PendingIntent.getActivity(this, 2, Intent(this, MainActivity::class.java).setAction(MainActivity.ACTION_TOGGLE_KEYBOARD), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val settings = PendingIntent.getActivity(this, 4, Intent(this, SettingsActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(resources.getIdentifier("ic_stat", "drawable", packageName).takeIf { it != 0 } ?: android.R.drawable.ic_menu_view)
            .setContentTitle("Pave")
            .setContentText("Compositor running: socket in Termux's tmp directory")
            .setContentIntent(open)
            .setOngoing(true)
            .addAction(Notification.Action.Builder(null, "Keyboard", keyboard).build())
            .addAction(Notification.Action.Builder(null, "Settings", settings).build())
            .addAction(Notification.Action.Builder(null, "Stop", stop).build())
            .build()
    }

    companion object {
        const val CHANNEL = "compositor"
        const val ID = 1
        const val ACTION_STOP = "com.termux.pave.STOP"

        private var instance: CompositorService? = null

        /** `quit` on the control socket (called from its thread by JNI): the same as the notification's Stop button, without starting a JVM tool. */
        @JvmStatic
        fun quit() {
            val s = instance ?: return
            Handler(Looper.getMainLooper()).post { s.shutDown() }
        }
    }
}
