package com.moh.companion.ui.assistant

import com.moh.companion.net.MohException

/** Текст ошибки для пользователя. Исключения моста наружу не показываются как есть. */
internal fun Throwable.userMessage(): String = when (this) {
    is MohException.Unauthorized -> "Устройство отозвано на ПК. Сопрягите телефон заново."
    is MohException.Offline -> "Нет связи с ПК. Проверьте, что Moh запущен и телефон в той же сети."
    is MohException.Untrusted -> "Сертификат ПК не совпадает с сохранённым. Сопрягите телефон заново."
    is MohException.NotPaired -> "Телефон не сопряжён с ПК."
    is MohException.Protocol -> "ПК вернул неожиданный ответ."
    is MohException.Server -> serverError.ifBlank { "Ошибка ПК (HTTP $status)." }
    else -> message?.takeIf { it.isNotBlank() } ?: "Неизвестная ошибка."
}
