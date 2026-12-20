package com.moh.companion.net

import kotlin.math.min

/** Backoff переподключения: 0,5 с, удвоение, потолок 30 с. */
object Backoff {
    const val INITIAL_MS = 500L
    const val MAX_MS = 30_000L

    /** Задержка перед попыткой номер [attempt] (с нуля): 500, 1000, 2000, … 30000. */
    fun delayMs(attempt: Int): Long {
        require(attempt >= 0) { "attempt must be >= 0" }
        val shift = attempt.coerceAtMost(16)
        return min(INITIAL_MS shl shift, MAX_MS)
    }
}
