package com.moh.companion.notify

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build

/**
 * Каналы Android. Важность задана здесь; звук и вибрацию пользователь меняет в системе.
 * Значения importance — константы NotificationManager: MIN=1, DEFAULT=3, HIGH=4.
 */
enum class NotifyChannel(val id: String, val label: String, val importance: Int) {
    QUESTIONS("questions", "Вопросы агента", 4),
    ANSWERS("answers", "Ответы агента", 3),
    ERRORS("errors", "Ошибки", 4),
    TASKS("tasks", "Задачи", 3),
    ASSISTANT("assistant", "Ассистент", 3),
    SERVICE("service", "Служебные (соединение с ПК)", 1),
}

object NotifyChannels {
    fun createAll(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = context.getSystemService(NotificationManager::class.java)
        for (channel in NotifyChannel.entries) {
            manager.createNotificationChannel(NotificationChannel(channel.id, channel.label, channel.importance))
        }
    }
}
