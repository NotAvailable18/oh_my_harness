package com.moh.companion.ui.chat

import com.moh.companion.net.dto.SessionMeta
import java.time.Instant
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.util.Locale

/** Форматирование чисел, длительностей и дат чата. Чистая логика, без Android. */
object ChatFormat {

    /** Токены: 0, 532, 4.2k, 12k, 1.25M (как fmtTok в ui-mobile). */
    fun tokens(n: Long): String = when {
        n <= 0L -> "0"
        n < 1_000L -> n.toString()
        n < 1_000_000L -> {
            val k = n / 1000.0
            if (n < 10_000L) String.format(Locale.ROOT, "%.1fk", k) else String.format(Locale.ROOT, "%.0fk", k)
        }
        else -> {
            val m = n / 1_000_000.0
            if (n < 10_000_000L) String.format(Locale.ROOT, "%.2fM", m) else String.format(Locale.ROOT, "%.1fM", m)
        }
    }

    /** Длительность: 850мс, 2.4с. Пусто для нуля (как fmtMs). */
    fun duration(ms: Long): String = when {
        ms <= 0L -> ""
        ms >= 1000L -> String.format(Locale.ROOT, "%.1fс", ms / 1000.0)
        else -> "${ms}мс"
    }

    /** Скорость: «42.5 ток/с», или «—», если неизвестна. */
    fun rate(tokPerSec: Double): String =
        if (tokPerSec.isNaN() || tokPerSec <= 0.0) "—" else String.format(Locale.ROOT, "%.1f ток/с", tokPerSec)

    /** Обрезка длинного вывода с многоточием. */
    fun short(text: String, max: Int): String = if (text.length > max) text.take(max) + "…" else text

    /** Разбор времени из JSON сервера (RFC 3339, например 2026-12-19T01:03:54.123Z). */
    fun parseInstant(iso: String): Instant? = try {
        Instant.parse(iso)
    } catch (e: DateTimeParseException) {
        try {
            OffsetDateTime.parse(iso).toInstant()
        } catch (e2: DateTimeParseException) {
            null
        }
    }

    /** Дата в списке: сегодня — «ЧЧ:мм», иначе «дд.ММ» (как fmtDate в ui-mobile). */
    fun sessionDate(iso: String, now: Instant, zone: ZoneId): String {
        val at = parseInstant(iso) ?: return ""
        val local = at.atZone(zone)
        val today = now.atZone(zone).toLocalDate()
        val pattern = if (local.toLocalDate() == today) "HH:mm" else "dd.MM"
        return DateTimeFormatter.ofPattern(pattern, Locale.ROOT).format(local)
    }

    /** Строка под названием сессии: «12 сообщ. · ~3.4k ток · 14:05 · model». */
    fun sessionSubtitle(meta: SessionMeta, now: Instant, zone: ZoneId): String = listOfNotNull(
        "${meta.messages} сообщ.",
        "~${tokens(meta.estTokens)} ток",
        sessionDate(meta.updatedAt, now, zone).takeIf { it.isNotEmpty() },
        meta.model?.takeIf { it.isNotBlank() },
    ).joinToString(" · ")
}
