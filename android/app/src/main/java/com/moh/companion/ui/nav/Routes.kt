package com.moh.companion.ui.nav

import kotlinx.serialization.Serializable

// Типобезопасные маршруты navigation-compose. Пары экранов сопряжения и вкладки — верхний уровень.

@Serializable object WelcomeRoute
@Serializable object QrScanRoute
@Serializable object ManualPairRoute

@Serializable object ChatRoute
@Serializable object AssistantRoute
@Serializable object TasksRoute
@Serializable object NotesRoute
@Serializable object MoreRoute

@Serializable object ProjectsRoute
@Serializable object ProfilesRoute
@Serializable object BgRoute
/** Суб-агенты; workspaceId подставляет проект из чата, null — первый проект (как раньше). */
@Serializable data class SubAgentsRoute(val workspaceId: String? = null)
@Serializable object SettingsRoute
@Serializable object NotificationSettingsRoute
@Serializable object EventLogRoute
@Serializable object DevicesRoute
