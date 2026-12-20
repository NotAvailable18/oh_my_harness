package com.moh.companion.ui.pairing

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.app.ActivityCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.moh.companion.pairing.LOCAL_NETWORK_PERMISSION
import com.moh.companion.pairing.hasLocalNetworkPermission
import com.moh.companion.pairing.localNetworkPermissionRequired

/**
 * Первый запуск: способы сопряжения. На Android 17+ до сопряжения запрашивается доступ
 * к локальной сети: без него телефон физически не видит ПК в LAN.
 */
@Composable
fun WelcomeScreen(onScanQr: () -> Unit, onManual: () -> Unit) {
    val context = LocalContext.current
    var permissionGranted by remember { mutableStateOf(hasLocalNetworkPermission(context)) }
    var permissionDenied by remember { mutableStateOf(false) }
    val permissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        permissionGranted = granted
        permissionDenied = !granted
    }
    // После отказа система перестаёт показывать диалог: помочь могут только настройки.
    // Состояние перепроверяем при возврате на экран (разрешение могли включить в настройках).
    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                permissionGranted = hasLocalNetworkPermission(context)
                permissionDenied = false
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }
    val activity = context as? Activity
    val permanentlyDenied = permissionDenied &&
        activity != null &&
        !ActivityCompat.shouldShowRequestPermissionRationale(activity, LOCAL_NETWORK_PERMISSION)

    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text("Moh", style = MaterialTheme.typography.displayMedium)
        Spacer(Modifier.height(12.dp))
        Text(
            "Подключите телефон к Moh на ПК. На ПК откройте пункт «Подключить телефон…» в трее: там показан QR-код и 6-значный код.",
            style = MaterialTheme.typography.bodyLarge,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(32.dp))
        if (localNetworkPermissionRequired() && !permissionGranted) {
            Text(
                "Нужен доступ к локальной сети",
                style = MaterialTheme.typography.titleMedium,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(4.dp))
            Text(
                if (permanentlyDenied) {
                    "Android навсегда заблокировал приложению доступ к локальной сети. Включите его в настройках приложения."
                } else {
                    "Android 17 блокирует приложениям доступ к локальной сети без разрешения. Без него телефон не сможет достучаться до Moh на ПК."
                },
                style = MaterialTheme.typography.bodyMedium,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(12.dp))
            if (permanentlyDenied) {
                Button(
                    onClick = {
                        val intent = Intent(
                            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            Uri.fromParts("package", context.packageName, null),
                        )
                        try {
                            context.startActivity(intent)
                        } catch (e: android.content.ActivityNotFoundException) {
                            // На устройстве нет экрана настроек приложения: пользователь увидит экран как есть
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Открыть настройки") }
            } else {
                Button(
                    onClick = { permissionLauncher.launch(LOCAL_NETWORK_PERMISSION) },
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Разрешить доступ к локальной сети") }
            }
            Spacer(Modifier.height(24.dp))
        }
        Button(onClick = onScanQr, modifier = Modifier.fillMaxWidth()) { Text("Сканировать QR") }
        Spacer(Modifier.height(12.dp))
        OutlinedButton(onClick = onManual, modifier = Modifier.fillMaxWidth()) { Text("Ввести вручную") }
    }
}
