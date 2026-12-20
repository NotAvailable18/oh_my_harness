package com.moh.companion.notify

import com.moh.companion.net.ConnectionState

/** Текст служебного уведомления по состоянию соединения и признаку «агент работает». */
object ConnectionStatus {
    fun text(state: ConnectionState, agentBusy: Boolean, pcName: String?): String {
        val pc = pcName?.takeIf { it.isNotBlank() } ?: "ПК"
        return when (state) {
            ConnectionState.Idle -> "Ожидание подключения"
            ConnectionState.Connecting -> "Подключение к $pc…"
            ConnectionState.Online -> if (agentBusy) "Агент работает…" else "Подключено к $pc"
            is ConnectionState.Offline -> "Нет связи, переподключение…"
            ConnectionState.Revoked -> "Устройство отозвано на ПК"
        }
    }
}
