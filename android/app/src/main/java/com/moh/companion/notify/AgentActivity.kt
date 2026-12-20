package com.moh.companion.notify

import com.moh.companion.net.MohEnvelope
import kotlinx.serialization.json.JsonObject

/**
 * Признак «агент работает» по moh://event: `round` открывает ход сессии, `turn_end` и `done` закрывают его.
 * Ход без sid учитывается под пустым ключом. Нужен для строки «Агент работает…» в служебном уведомлении.
 */
class AgentActivity {
    private val active = LinkedHashSet<String>()

    val busy: Boolean
        @Synchronized get() = active.isNotEmpty()

    /** true, если признак «агент работает» изменился. */
    @Synchronized
    fun onEvent(envelope: MohEnvelope): Boolean {
        if (envelope.name != NotifyMapper.EVENT) return false
        val payload = envelope.payload as? JsonObject ?: return false
        val key = payload.string("sid").orEmpty()
        val before = active.isNotEmpty()
        when (payload.string("type")) {
            "round" -> active.add(key)
            "turn_end", "done" -> active.remove(key)
            else -> Unit
        }
        return before != active.isNotEmpty()
    }

    /** Сбрасывает признак (связь потеряна: завершение хода могло быть пропущено). true, если было активно. */
    @Synchronized
    fun reset(): Boolean {
        val before = active.isNotEmpty()
        active.clear()
        return before
    }
}
