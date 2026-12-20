package com.moh.companion.ui.more

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AccountCircle
import androidx.compose.material.icons.filled.Bolt
import androidx.compose.material.icons.filled.Devices
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Groups
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector

/** Пункт вкладки «Ещё». Иконка декоративная: подпись уже описывает действие. */
private class MoreEntry(val label: String, val icon: ImageVector, val onClick: () -> Unit)

/** Вкладка «Ещё»: проекты, профили, фоновые задачи, суб-агенты, настройки, уведомления, устройства. */
@Composable
fun MoreScreen(
    onProjects: () -> Unit,
    onProfiles: () -> Unit,
    onBg: () -> Unit,
    onSubagents: () -> Unit,
    onSettings: () -> Unit,
    onNotifications: () -> Unit,
    onDevices: () -> Unit,
) {
    val entries = listOf(
        MoreEntry("Проекты", Icons.Filled.Folder, onProjects),
        MoreEntry("Профили", Icons.Filled.AccountCircle, onProfiles),
        MoreEntry("Фоновые задачи", Icons.Filled.Bolt, onBg),
        MoreEntry("Суб-агенты", Icons.Filled.Groups, onSubagents),
        MoreEntry("Настройки", Icons.Filled.Settings, onSettings),
        MoreEntry("Уведомления", Icons.Filled.Notifications, onNotifications),
        MoreEntry("Устройства и подключение", Icons.Filled.Devices, onDevices),
    )
    Scaffold(topBar = { TopAppBar(title = { Text("Ещё") }) }) { padding ->
        LazyColumn(modifier = Modifier.fillMaxSize().padding(padding)) {
            items(entries, key = { it.label }) { entry ->
                ListItem(
                    leadingContent = { Icon(entry.icon, contentDescription = null) },
                    modifier = Modifier.clickable(onClick = entry.onClick),
                ) {
                    Text(entry.label)
                }
            }
        }
    }
}
