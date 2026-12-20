package com.moh.companion.notify

import com.moh.companion.net.MohEnvelope
import kotlinx.serialization.json.JsonObject
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** Строка ленты событий: имя кадра, время, короткая сводка полезной нагрузки. */
data class EventRow(val name: String, val time: String, val seq: Long, val summary: String)

/** Однострочная сводка кадра для ленты (без Android). */
object EventSummary {
    private const val MAX_CHARS = 140
    private val DETAIL_KEYS = listOf("name", "error", "text", "answer", "round", "qid")
    private val WHITESPACE = Regex("\\s+")

    fun of(envelope: MohEnvelope): String {
        val payload = envelope.payload as? JsonObject
        val raw = when (envelope.name) {
            NotifyMapper.NOTIFY -> listOfNotNull(payload?.string("title"), payload?.string("body"))
                .filter { it.isNotBlank() }
                .joinToString(": ")
            MohEnvelope.LAGGED -> "пропущено кадров: ${payload?.string("missed") ?: "0"}"
            else -> if (payload?.string("type") != null) typed(payload) else envelope.payload.toString()
        }
        return clip(raw)
    }

    /** Тип события и первое содержательное поле: `done · error: boom`. */
    private fun typed(payload: JsonObject): String {
        val type = payload.string("type").orEmpty()
        val detail = DETAIL_KEYS.firstNotNullOfOrNull { key ->
            payload.string(key)?.takeIf { it.isNotBlank() }?.let { "$key: $it" }
        }
        return listOfNotNull(type.ifBlank { null }, detail).joinToString(" · ")
    }

    internal fun clip(text: String): String {
        val flat = text.replace(WHITESPACE, " ").trim()
        return when {
            flat.isEmpty() -> "—"
            flat.length <= MAX_CHARS -> flat
            else -> flat.take(MAX_CHARS - 1) + "…"
        }
    }
}

/** Строки ленты: новые сверху. */
object EventFeed {
    private val TIME: DateTimeFormatter = DateTimeFormatter.ofPattern("dd.MM HH:mm:ss")

    fun rows(entries: List<MohEnvelope>, zone: ZoneId): List<EventRow> = entries.asReversed().map { env ->
        EventRow(name = env.name, time = formatTime(env.ts, zone), seq = env.seq, summary = EventSummary.of(env))
    }

    fun formatTime(epochMillis: Long, zone: ZoneId): String =
        if (epochMillis <= 0L) "—" else TIME.format(Instant.ofEpochMilli(epochMillis).atZone(zone))
}
