package com.moh.companion.ui.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.moh.companion.net.dto.SessionMeta
import com.moh.companion.net.dto.Workspace
import java.time.Instant
import java.time.ZoneId

/**
 * Содержимое drawer: проекты и их чаты. Тап по чату открывает его, «⋯» — действия.
 * Ошибка одного проекта не скрывает остальные.
 */
@Composable
fun ChatDrawer(
    state: ChatUiState,
    onNewChat: (Workspace) -> Unit,
    onOpen: (Workspace, SessionMeta) -> Unit,
    onMore: (Workspace, SessionMeta) -> Unit,
    onArchive: (Workspace) -> Unit,
    onRetry: () -> Unit,
) {
    val activeId = state.workspace?.id
    LazyColumn(
        modifier = Modifier.fillMaxHeight().width(320.dp),
        contentPadding = PaddingValues(bottom = 16.dp),
    ) {
        item(key = "title") {
            Text(
                text = "Проекты и чаты",
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 24.dp, bottom = 8.dp),
            )
        }
        state.groupsError?.let { error ->
            item(key = "groups-error") {
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = error,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(onClick = onRetry, modifier = Modifier.heightIn(min = 48.dp)) { Text("Повторить") }
                }
            }
        }
        if (state.groupsLoading && state.groups.isEmpty()) {
            item(key = "loading") {
                CircularProgressIndicator(Modifier.padding(start = 24.dp, top = 12.dp).size(24.dp))
            }
        }
        if (!state.groupsLoading && state.groups.isEmpty() && state.groupsError == null) {
            item(key = "no-projects") {
                Text(
                    text = "Проектов нет. Добавьте проект в разделе «Ещё» → «Проекты».",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp),
                )
            }
        }
        state.groups.forEach { group ->
            val ws = group.workspace
            item(key = "ws-${ws.id}") {
                WorkspaceHeader(
                    workspace = ws,
                    active = ws.id == activeId,
                    onNew = { onNewChat(ws) },
                )
            }
            val sessions = group.sessions
            val groupError = group.error
            when {
                groupError != null -> item(key = "ws-err-${ws.id}") {
                    Text(
                        text = groupError,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                        modifier = Modifier.padding(start = 28.dp, end = 16.dp, bottom = 8.dp),
                    )
                }
                sessions == null -> item(key = "ws-load-${ws.id}") {
                    CircularProgressIndicator(Modifier.padding(start = 28.dp, bottom = 8.dp).size(20.dp))
                }
                sessions.isEmpty() -> item(key = "ws-empty-${ws.id}") {
                    Text(
                        text = "Чатов пока нет",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(start = 28.dp, bottom = 8.dp),
                    )
                }
                else -> items(items = sessions, key = { "s-${ws.id}-${it.id}" }) { meta ->
                    SessionRow(
                        meta = meta,
                        selected = meta.id == state.sid,
                        onClick = { onOpen(ws, meta) },
                        onMore = { onMore(ws, meta) },
                    )
                }
            }
        }
        val archiveTarget = state.workspace
        if (archiveTarget != null) {
            item(key = "archive") {
                HorizontalDivider(Modifier.padding(top = 12.dp))
                TextButton(
                    onClick = { onArchive(archiveTarget) },
                    modifier = Modifier.padding(horizontal = 12.dp).heightIn(min = 48.dp),
                ) {
                    Icon(Icons.Filled.Archive, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text("Архив чатов «${archiveTarget.name.ifBlank { archiveTarget.path }}»")
                }
            }
        }
    }
}

@Composable
private fun WorkspaceHeader(workspace: Workspace, active: Boolean, onNew: () -> Unit) {
    val tint = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 4.dp, top = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Filled.Folder, contentDescription = null, tint = tint)
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(
                text = workspace.name.ifBlank { workspace.path },
                style = MaterialTheme.typography.titleSmall,
                color = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = workspace.path,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        IconButton(onClick = onNew) {
            Icon(Icons.Filled.Add, contentDescription = "Новый чат в проекте «${workspace.name.ifBlank { workspace.path }}»")
        }
    }
}

@Composable
private fun SessionRow(meta: SessionMeta, selected: Boolean, onClick: () -> Unit, onMore: () -> Unit) {
    val title = meta.title.ifBlank { "Новый чат" }
    val background = if (selected) {
        MaterialTheme.colorScheme.primaryContainer
    } else {
        MaterialTheme.colorScheme.surface.copy(alpha = 0f)
    }
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .background(background)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(start = 28.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(vertical = 6.dp)) {
            Text(
                text = title,
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = ChatFormat.sessionSubtitle(meta, Instant.now(), ZoneId.systemDefault()),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        IconButton(onClick = onMore) {
            Icon(Icons.Filled.MoreVert, contentDescription = "Действия с чатом «$title»")
        }
    }
}
