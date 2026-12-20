package com.moh.companion.ui.tasks

import com.moh.companion.net.MohException

/** Текст ошибки для пользователя. Технические детали (трассы, коды) не показываем. */
internal fun Throwable.humanError(): String = when (this) {
    is MohException.Unauthorized -> "Устройство отозвано на ПК. Сопрягите телефон заново."
    is MohException.Offline -> "Нет связи с ПК. Проверьте сеть и повторите."
    is MohException.Untrusted -> "Сертификат ПК не совпал с сохранённым. Сопрягите устройство заново."
    is MohException.Server -> serverError.ifBlank { "Ошибка ПК (HTTP $status)" }
    is MohException.Protocol -> "ПК вернул неожиданный ответ."
    MohException.NotPaired -> "Устройство не сопряжено с ПК."
    else -> message?.takeIf { it.isNotBlank() } ?: "Неизвестная ошибка."
}
