package com.moh.companion.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import com.moh.companion.AppContainer
import com.moh.companion.data.local.PairingSnapshot
import com.moh.companion.data.local.PairingStatus
import com.moh.companion.notify.ConnectionService
import com.moh.companion.ui.nav.ManualPairRoute
import com.moh.companion.ui.nav.QrScanRoute
import com.moh.companion.ui.nav.WelcomeRoute
import com.moh.companion.ui.pairing.ManualPairScreen
import com.moh.companion.ui.pairing.QrScanScreen
import com.moh.companion.ui.pairing.RevokedScreen
import com.moh.companion.ui.pairing.WelcomeScreen
import com.moh.companion.ui.theme.MohThemeHost

/** Контейнер зависимостей для экранов; предоставляется в MainActivity. */
val LocalAppContainer = staticCompositionLocalOf<AppContainer> { error("AppContainer is not provided") }

/**
 * Корень. Ветвление по состоянию сопряжения: не сопряжено → Welcome, отозвано → RevokedScreen,
 * сопряжено → основной каркас. Пока состояние не прочитано, ничего не показываем (без мигания).
 */
@Composable
fun MohRoot() {
    // Режим темы из настроек (системная / светлая / тёмная) применяется ко всему корню
    MohThemeHost { MohRootContent() }
}

@Composable
private fun MohRootContent() {
    val container = LocalAppContainer.current
    val snapshot by container.pairingStore.snapshotFlow.collectAsStateWithLifecycle<PairingSnapshot?>(initialValue = null)
    when (snapshot?.status) {
        null -> Box(Modifier.fillMaxSize())
        PairingStatus.UNPAIRED -> PairingNavHost()
        PairingStatus.REVOKED -> RevokedScreen(pcName = snapshot?.pcName)
        PairingStatus.PAIRED -> {
            PairedEffects()
            MainScaffold()
        }
    }
}

@Composable
private fun PairingNavHost() {
    val nav = rememberNavController()
    NavHost(navController = nav, startDestination = WelcomeRoute) {
        composable<WelcomeRoute> {
            WelcomeScreen(
                onScanQr = { nav.navigate(QrScanRoute) },
                onManual = { nav.navigate(ManualPairRoute) },
            )
        }
        composable<QrScanRoute> {
            QrScanScreen(onBack = { nav.popBackStack() })
        }
        composable<ManualPairRoute> {
            ManualPairScreen(onBack = { nav.popBackStack() })
        }
    }
}

/** Действия при входе в сопряжённое состояние: запуск сервиса соединения. Разрешение на уведомления запрашивается в настройках уведомлений. */
@Composable
private fun PairedEffects() {
    val context = LocalContext.current
    LaunchedEffect(Unit) {
        ConnectionService.start(context)
    }
}
