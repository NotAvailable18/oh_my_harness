package com.moh.companion.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.moh.companion.data.local.PairingSnapshot
import com.moh.companion.net.MohEnvelope
import com.moh.companion.ui.LocalAppContainer
import kotlinx.coroutines.launch
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

private val TIME_FORMAT: DateTimeFormatter = DateTimeFormatter.ofPattern("dd.MM.yyyy HH:mm")

private fun formatTime(epochMillis: Long?): String =
    epochMillis?.let { TIME_FORMAT.format(Instant.ofEpochMilli(it).atZone(ZoneId.systemDefault())) } ?: "—"

/** Устройство и подключение: имя ПК, адрес, отпечаток, последнее подключение, «Отключить и забыть», лента событий. */
@Composable
fun DevicesScreen(onBack: () -> Unit) {
    val container = LocalAppContainer.current
    val scope = rememberCoroutineScope()
    val snapshot by container.pairingStore.snapshotFlow.collectAsStateWithLifecycle<PairingSnapshot?>(initialValue = null)
    val events by container.eventLog.entries.collectAsStateWithLifecycle()
    var confirm by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Устройства и подключение") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад")
                    }
                },
            )
        },
    ) { padding ->
        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(padding),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item { Text("Компьютер", style = MaterialTheme.typography.titleMedium) }
            item { Text("Имя: ${snapshot?.pcName ?: "—"}") }
            item { Text("Адрес: ${snapshot?.host ?: "—"}:${snapshot?.port ?: "—"}") }
            item {
                Text(
                    "Отпечаток: ${snapshot?.fingerprint ?: "—"}",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            item { Text("Последнее подключение: ${formatTime(snapshot?.lastConnectedAt)}") }
            error?.let { message ->
                item { Text(message, color = MaterialTheme.colorScheme.error) }
            }
            item {
                Button(
                    onClick = { confirm = true },
                    enabled = !busy && snapshot?.endpoint() != null,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text("Отключить и забыть")
                }
            }
            item { HorizontalDivider(Modifier.padding(vertical = 8.dp)) }
            item { Text("Лента событий", style = MaterialTheme.typography.titleMedium) }
            if (events.isEmpty()) {
                item { Text("Событий пока нет.", style = MaterialTheme.typography.bodyMedium) }
            }
            items(events.asReversed()) { env: MohEnvelope ->
                Text(
                    "${formatTime(env.ts)}  ${env.name}  seq=${env.seq}",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }

    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text("Отключить и забыть ПК?") },
            text = {
                Text("Телефон отзовёт свой доступ на ПК и сотрёт сопряжение. Чтобы подключиться снова, понадобится новый код.")
            },
            confirmButton = {
                TextButton(onClick = {
                    confirm = false
                    busy = true
                    error = null
                    scope.launch {
                        try {
                            container.pairing.forget()
                        } catch (e: com.moh.companion.net.MohException) {
                            error = "Не удалось отозвать устройство на ПК. Телефон всё равно забудет ПК; отзовите его на ПК вручную."
                        } finally {
                            container.forgetLocal()
                            busy = false
                        }
                    }
                }) {
                    Text("Отключить")
                }
            },
            dismissButton = {
                TextButton(onClick = { confirm = false }) { Text("Отмена") }
            },
        )
    }
}
