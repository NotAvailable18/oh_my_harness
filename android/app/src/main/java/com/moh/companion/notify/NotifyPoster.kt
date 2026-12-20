package com.moh.companion.notify

import android.Manifest
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.moh.companion.MainActivity
import java.util.concurrent.atomic.AtomicInteger

/**
 * Публикация уведомлений в канал категории. Тап открывает MainActivity с extras перехода
 * (см. NotifyIntents); MainActivity передаёт его в DeepLinkBus.
 */
class NotifyPoster(private val context: Context) {
    private val nextId = AtomicInteger(NOTIFICATION_ID_BASE)

    fun post(draft: NotifyDraft) {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        val manager = NotificationManagerCompat.from(context)
        if (!manager.areNotificationsEnabled()) return

        val id = nextId.incrementAndGet()
        val intent = Intent(context, MainActivity::class.java).apply {
            action = NotifyIntents.ACTION_OPEN
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP
            NotifyIntents.putLink(this, draft.target)
        }
        val pending = PendingIntent.getActivity(
            context,
            id,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = NotificationCompat.Builder(context, draft.category.channel.id)
            .setSmallIcon(android.R.drawable.stat_notify_chat)
            .setContentTitle(draft.title)
            .setContentText(draft.body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(draft.body))
            .setContentIntent(pending)
            .setAutoCancel(true)
            .setPriority(
                if (draft.category.channel.importance >= 4) NotificationCompat.PRIORITY_HIGH
                else NotificationCompat.PRIORITY_DEFAULT,
            )
            .build()
        try {
            manager.notify(id, notification)
        } catch (e: SecurityException) {
            // разрешение отозвано между проверкой и публикацией: тихо пропускаем
        }
    }

    companion object {
        const val NOTIFICATION_ID_BASE = 1000
    }
}
