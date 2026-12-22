package com.moh.companion.ui

import android.app.Activity
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Checklist
import androidx.compose.material.icons.filled.Chat
import androidx.compose.material.icons.filled.MoreHoriz
import androidx.compose.material.icons.filled.Notes
import androidx.compose.material.icons.filled.SmartToy
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.windowsizeclass.WindowWidthSizeClass
import androidx.compose.material3.windowsizeclass.calculateWindowSizeClass
import androidx.compose.material3.windowsizeclass.ExperimentalMaterial3WindowSizeClassApi
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavDestination
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.NavDestination.Companion.hierarchy
import androidx.navigation.toRoute
import com.moh.companion.ui.assistant.AssistantScreen
import com.moh.companion.ui.bg.BgScreen
import com.moh.companion.ui.chat.ChatScreen
import com.moh.companion.ui.more.MoreScreen
import com.moh.companion.ui.nav.AssistantRoute
import com.moh.companion.ui.nav.BgRoute
import com.moh.companion.ui.nav.DeepLink
import com.moh.companion.ui.nav.DeepLinkBus
import com.moh.companion.ui.nav.ChatRoute
import com.moh.companion.ui.nav.DevicesRoute
import com.moh.companion.ui.nav.EventLogRoute
import com.moh.companion.ui.nav.MoreRoute
import com.moh.companion.ui.nav.NotesRoute
import com.moh.companion.ui.nav.NotificationSettingsRoute
import com.moh.companion.ui.nav.ProfilesRoute
import com.moh.companion.ui.nav.ProjectsRoute
import com.moh.companion.ui.nav.SettingsRoute
import com.moh.companion.ui.nav.SubAgentsRoute
import com.moh.companion.ui.nav.TasksRoute
import com.moh.companion.ui.notes.NotesScreen
import com.moh.companion.ui.profiles.ProfilesScreen
import com.moh.companion.ui.projects.ProjectsScreen
import com.moh.companion.ui.settings.DevicesScreen
import com.moh.companion.ui.settings.EventLogScreen
import com.moh.companion.ui.settings.NotificationSettingsScreen
import com.moh.companion.ui.settings.SettingsScreen
import com.moh.companion.ui.subagents.SubAgentsScreen
import com.moh.companion.ui.tasks.TasksScreen

/** Вкладки нижней панели (на компактных экранах) и NavigationRail (на средних и больших). */
enum class MainTab(val label: String, val icon: ImageVector, val route: Any) {
    CHAT("Чат", Icons.Filled.Chat, ChatRoute),
    ASSISTANT("Ассистент", Icons.Filled.SmartToy, AssistantRoute),
    TASKS("Задачи", Icons.Filled.Checklist, TasksRoute),
    NOTES("Заметки", Icons.Filled.Notes, NotesRoute),
    MORE("Ещё", Icons.Filled.MoreHoriz, MoreRoute),
}

@OptIn(ExperimentalMaterial3WindowSizeClassApi::class)
@Composable
fun MainScaffold() {
    val activity = LocalContext.current as Activity
    val useRail = calculateWindowSizeClass(activity).widthSizeClass != WindowWidthSizeClass.Compact
    val nav = rememberNavController()
    val backStack by nav.currentBackStackEntryAsState()
    val destination = backStack?.destination

    // Переход из уведомления: переключаем вкладку; сам экран забирает ссылку (consume) при показе.
    val pendingLink by DeepLinkBus.pending.collectAsStateWithLifecycle()
    LaunchedEffect(pendingLink) {
        val target = when (pendingLink) {
            is DeepLink.Session, is DeepLink.Question -> MainTab.CHAT
            is DeepLink.Task -> MainTab.TASKS
            is DeepLink.Assistant -> MainTab.ASSISTANT
            null -> null
        }
        if (target != null) nav.navigateTab(target)
    }

    Scaffold(
        bottomBar = {
            if (!useRail) {
                NavigationBar {
                    MainTab.entries.forEach { tab ->
                        NavigationBarItem(
                            selected = destination.isTab(tab),
                            onClick = { nav.navigateTab(tab) },
                            icon = { Icon(tab.icon, contentDescription = tab.label) },
                            label = { Text(tab.label) },
                        )
                    }
                }
            }
        },
        // Внешний Scaffold не добавляет системные инсеты контенту: внутренние экраны сами
        // обрабатывают верх (свой TopAppBar), а низ уже покрыт измеренной высотой bottomBar
        // (NavigationBar включает в неё инсет системной навигации). Если оставить дефолтные
        // systemBars, высота статус-бара учитывается дважды и топпбар всех экранов опускается
        // на неё повторно.
        contentWindowInsets = WindowInsets(0, 0, 0, 0),
    ) { padding ->
        Row(Modifier.fillMaxSize().padding(padding)) {
            if (useRail) {
                NavigationRail {
                    MainTab.entries.forEach { tab ->
                        NavigationRailItem(
                            selected = destination.isTab(tab),
                            onClick = { nav.navigateTab(tab) },
                            icon = { Icon(tab.icon, contentDescription = tab.label) },
                            label = { Text(tab.label) },
                        )
                    }
                }
            }
            NavHost(
                navController = nav,
                startDestination = ChatRoute,
                modifier = Modifier.weight(1f).fillMaxHeight(),
            ) {
                composable<ChatRoute> {
                    ChatScreen(onSubagents = { wsId -> nav.navigate(SubAgentsRoute(wsId)) })
                }
                composable<AssistantRoute> { AssistantScreen() }
                composable<TasksRoute> { TasksScreen() }
                composable<NotesRoute> { NotesScreen() }
                composable<MoreRoute> {
                    MoreScreen(
                        onProjects = { nav.navigate(ProjectsRoute) },
                        onProfiles = { nav.navigate(ProfilesRoute) },
                        onBg = { nav.navigate(BgRoute) },
                        onSubagents = { nav.navigate(SubAgentsRoute()) },
                        onSettings = { nav.navigate(SettingsRoute) },
                        onNotifications = { nav.navigate(NotificationSettingsRoute) },
                        onDevices = { nav.navigate(DevicesRoute) },
                    )
                }
                composable<ProjectsRoute> { ProjectsScreen(onBack = { nav.popBackStack() }) }
                composable<ProfilesRoute> { ProfilesScreen(onBack = { nav.popBackStack() }) }
                composable<BgRoute> { BgScreen(onBack = { nav.popBackStack() }) }
                composable<SubAgentsRoute> {
                    val wsId = nav.currentBackStackEntry?.toRoute<SubAgentsRoute>()?.workspaceId
                    SubAgentsScreen(onBack = { nav.popBackStack() }, workspaceId = wsId)
                }
                composable<SettingsRoute> {
                    SettingsScreen(
                        onBack = { nav.popBackStack() },
                        onDevices = { nav.navigate(DevicesRoute) },
                        onNotifications = { nav.navigate(NotificationSettingsRoute) },
                    )
                }
                composable<NotificationSettingsRoute> {
                    NotificationSettingsScreen(
                        onBack = { nav.popBackStack() },
                        onEventLog = { nav.navigate(EventLogRoute) },
                    )
                }
                composable<EventLogRoute> { EventLogScreen(onBack = { nav.popBackStack() }) }
                composable<DevicesRoute> { DevicesScreen(onBack = { nav.popBackStack() }) }
            }
        }
    }
}

private fun NavDestination?.isTab(tab: MainTab): Boolean {
    val hierarchy = this?.hierarchy ?: return false
    return hierarchy.any { d ->
        when (tab) {
            MainTab.CHAT -> d.hasRoute<ChatRoute>()
            MainTab.ASSISTANT -> d.hasRoute<AssistantRoute>()
            MainTab.TASKS -> d.hasRoute<TasksRoute>()
            MainTab.NOTES -> d.hasRoute<NotesRoute>()
            MainTab.MORE -> d.hasRoute<MoreRoute>() || d.hasRoute<ProjectsRoute>() ||
                d.hasRoute<ProfilesRoute>() || d.hasRoute<SettingsRoute>() ||
                d.hasRoute<NotificationSettingsRoute>() || d.hasRoute<EventLogRoute>() || d.hasRoute<DevicesRoute>() ||
                d.hasRoute<BgRoute>() || d.hasRoute<SubAgentsRoute>()
        }
    }
}

private fun NavHostController.navigateTab(tab: MainTab) {
    navigate(tab.route) {
        popUpTo(graph.startDestinationId) { saveState = true }
        launchSingleTop = true
        restoreState = true
    }
}
