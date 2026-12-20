package com.moh.companion.notify

/**
 * Отсекает повторы кадров шины. Кадр — повтор, если его seq уже принят и его ts не новее последнего принятого.
 * Сервер не переигрывает кадры при переподключении, поэтому это страховка. Перезапуск ПК сбрасывает seq,
 * но ts растёт, и такие кадры принимаются. Синтетические кадры (seq = 0, например moh://lagged) не фильтруются.
 */
class ReplayGuard {
    private var lastSeq = 0L
    private var lastTs = 0L

    /** true, если кадр новый и принят; false, если это повтор. */
    @Synchronized
    fun accept(seq: Long, ts: Long): Boolean {
        if (seq <= 0L) return true
        if (lastSeq > 0L && seq <= lastSeq && ts <= lastTs) return false
        lastSeq = seq
        lastTs = ts
        return true
    }
}
