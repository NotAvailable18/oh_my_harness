package com.moh.companion.data.local

import com.moh.companion.net.MohEnvelope
import com.moh.companion.notify.ReplayGuard
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Кольцевой буфер последних кадров (по умолчанию 200) для лент «Устройства» и «Лента событий».
 * [append] также отсекает повторы кадров: повтор не попадает ни в ленту, ни в уведомления.
 */
class EventLog(private val capacity: Int = 200) {
    private val buffer = ArrayDeque<MohEnvelope>(capacity)
    private val guard = ReplayGuard()
    private val _entries = MutableStateFlow<List<MohEnvelope>>(emptyList())

    /** Копия буфера, от старых к новым. */
    val entries: StateFlow<List<MohEnvelope>> = _entries.asStateFlow()

    /** true, если кадр добавлен; false, если это повтор уже принятого кадра. */
    @Synchronized
    fun append(envelope: MohEnvelope): Boolean {
        if (!guard.accept(envelope.seq, envelope.ts)) return false
        if (buffer.size == capacity) buffer.removeFirst()
        buffer.addLast(envelope)
        _entries.value = buffer.toList()
        return true
    }

    /** Очищает ленту. Признаки принятых кадров сохраняются, поэтому повторы не возвращаются. */
    @Synchronized
    fun clear() {
        buffer.clear()
        _entries.value = emptyList()
    }
}
