package com.moh.companion.notify

import com.moh.companion.net.ConnectionState
import org.junit.Assert.assertEquals
import org.junit.Test

class ConnectionStatusTest {

    @Test
    fun onlineNamesThePc() {
        assertEquals("Подключено к Рабочий ПК", ConnectionStatus.text(ConnectionState.Online, false, "Рабочий ПК"))
    }

    @Test
    fun onlineWhileAgentWorksSaysSo() {
        assertEquals("Агент работает…", ConnectionStatus.text(ConnectionState.Online, true, "PC"))
    }

    @Test
    fun blankNameFallsBackToGenericPc() {
        assertEquals("Подключено к ПК", ConnectionStatus.text(ConnectionState.Online, false, "  "))
        assertEquals("Подключение к ПК…", ConnectionStatus.text(ConnectionState.Connecting, false, null))
    }

    @Test
    fun offlineAndRevokedAndIdle() {
        assertEquals("Нет связи, переподключение…", ConnectionStatus.text(ConnectionState.Offline(5_000), false, "PC"))
        assertEquals("Устройство отозвано на ПК", ConnectionStatus.text(ConnectionState.Revoked, false, "PC"))
        assertEquals("Ожидание подключения", ConnectionStatus.text(ConnectionState.Idle, false, "PC"))
    }
}
