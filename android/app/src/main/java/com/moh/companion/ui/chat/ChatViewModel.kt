package com.moh.companion.ui.chat

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.moh.companion.AppContainer
import com.moh.companion.net.MohEnvelope
import com.moh.companion.net.dto.Attachment
import com.moh.companion.net.dto.Block
import com.moh.companion.net.dto.ContextReport
import com.moh.companion.net.dto.MohEvent
import com.moh.companion.net.dto.SessionMeta
import com.moh.companion.net.dto.SessionMetrics
import com.moh.companion.net.dto.Workspace
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * Экран чата. Состояние — [state] (immutable), действия — функции.
 * Живой ход читается из общего потока сокета и фильтруется по sid открытой сессии.
 * Ход запускается в области процесса, чтобы не обрываться при уходе с экрана.
 */
class ChatViewModel(private val container: AppContainer) : ViewModel() {

    private val chat = container.chat
    private val sessions = container.sessions
    private val workspaces = container.workspaces
    private val settingsRepo = container.settings
    private val profileRepo = container.profiles

    private val _state = MutableStateFlow(ChatUiState())
    val state: StateFlow<ChatUiState> = _state.asStateFlow()

    /** Варианты, на которые ответил этот клиент: pending_asks может показывать их до конца хода. */
    private val answeredItemIds = HashSet<String>()

    private var openJob: Job? = null

    init {
        viewModelScope.launch {
            container.socket.events.collect { onEnvelope(it) }
        }
        refreshGroups()
    }

    // ── Проекты и сессии ─────────────────────────────────────────────────────

    /** Перечитывает проекты и сессии каждого проекта. Ошибка одного проекта не скрывает остальные. */
    fun refreshGroups() {
        viewModelScope.launch {
            _state.update { it.copy(groupsLoading = true, groupsError = null) }
            try {
                val list = call { workspaces.list() }
                val groups = coroutineScope {
                    list.map { ws -> async { loadGroup(ws) } }.awaitAll()
                }
                _state.update { s ->
                    val current = s.workspace?.let { cur -> list.firstOrNull { it.id == cur.id } }
                    s.copy(
                        groups = groups,
                        groupsLoading = false,
                        workspace = current ?: list.firstOrNull(),
                    )
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(groupsLoading = false, groupsError = ChatLogic.describeError(e)) }
            }
        }
    }

    private suspend fun loadGroup(ws: Workspace): WorkspaceGroup = try {
        WorkspaceGroup(workspace = ws, sessions = call { sessions.list(ws.id) })
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        WorkspaceGroup(workspace = ws, error = ChatLogic.describeError(e))
    }

    /**
     * Открывает сессию [sid] или черновик (sid == null) в проекте [ws].
     * Повторное открытие той же сессии сохраняет живой ход.
     */
    fun open(ws: Workspace, sid: String?) {
        openJob?.cancel()
        val same = sid != null && _state.value.sid == sid
        if (sid == null) {
            _state.update {
                it.copy(
                    workspace = ws,
                    sid = null,
                    draft = true,
                    meta = null,
                    timeline = emptyList(),
                    timelineLoading = false,
                    live = LiveTurn(),
                    running = false,
                    metrics = null,
                    report = null,
                    error = null,
                    input = "",
                    attachments = emptyList(),
                    sheet = null,
                )
            }
            return
        }
        _state.update {
            it.copy(
                workspace = ws,
                sid = sid,
                draft = false,
                meta = if (same) it.meta else null,
                timeline = if (same) it.timeline else emptyList(),
                timelineLoading = !same,
                live = if (same) it.live else LiveTurn(),
                running = same && it.running,
                metrics = if (same) it.metrics else null,
                report = if (same) it.report else null,
                error = null,
                input = "",
                attachments = emptyList(),
                sheet = null,
            )
        }
        openJob = viewModelScope.launch {
            loadSnapshot(ws.id, sid, fresh = false)
            loadPendingAsks(sid)
            _state.update { s -> if (s.sid == sid) s.copy(timelineLoading = false) else s }
        }
    }

    /** Переход по уведомлению: ищет сессию по всем проектам, сначала в подсказанном. */
    fun openLink(sessionId: String, workspaceHint: String?) {
        viewModelScope.launch {
            try {
                val list = call { workspaces.list() }
                val ordered = list.sortedBy { if (it.id == workspaceHint) 0 else 1 }
                for (ws in ordered) {
                    val metas = soft { call { sessions.list(ws.id) } }.orEmpty()
                    if (metas.any { it.id == sessionId }) {
                        open(ws, sessionId)
                        refreshGroups()
                        return@launch
                    }
                }
                postError("Сессия не найдена на ПК.")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            }
        }
    }

    /** Убирает сессию из списка и закрывает её, если она открыта. */
    private fun afterSessionRemoved(workspaceId: String, sessionId: String) {
        _state.update { s ->
            val groups = s.groups.map { g ->
                if (g.workspace.id == workspaceId) g.copy(sessions = g.sessions?.filterNot { it.id == sessionId }) else g
            }
            val closesCurrent = s.sid == sessionId && s.workspace?.id == workspaceId
            if (closesCurrent) {
                s.copy(
                    groups = groups,
                    sid = null,
                    draft = false,
                    meta = null,
                    timeline = emptyList(),
                    timelineLoading = false,
                    live = LiveTurn(),
                    running = false,
                    metrics = null,
                    report = null,
                )
            } else {
                s.copy(groups = groups)
            }
        }
    }

    fun archiveSession(workspaceId: String, sessionId: String) {
        showSheet(null)
        viewModelScope.launch {
            try {
                call { sessions.archive(workspaceId, sessionId) }
                afterSessionRemoved(workspaceId, sessionId)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            }
        }
    }

    fun deleteSession(workspaceId: String, sessionId: String) {
        showSheet(null)
        viewModelScope.launch {
            try {
                call { sessions.delete(workspaceId, sessionId) }
                afterSessionRemoved(workspaceId, sessionId)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            }
        }
    }

    /** Подтверждение перед удалением сессии (из drawer или из меню открытой сессии). */
    fun askDelete(workspaceId: String, sessionId: String, title: String) {
        showSheet(ChatSheet.ConfirmDelete(workspaceId, sessionId, title))
    }

    fun archiveCurrent() {
        val s = _state.value
        val ws = s.workspace ?: return
        val sid = s.sid ?: return
        archiveSession(ws.id, sid)
    }

    fun askDeleteCurrent() {
        val s = _state.value
        val ws = s.workspace ?: return
        val sid = s.sid ?: return
        askDelete(ws.id, sid, s.meta?.title?.takeIf { it.isNotBlank() } ?: "Новый чат")
    }

    fun openArchived(workspaceId: String) {
        _state.update { it.copy(sheet = ChatSheet.Archived(workspaceId), archived = emptyList(), archivedLoading = true) }
        viewModelScope.launch {
            try {
                val list = call { sessions.archived(workspaceId) }
                _state.update { it.copy(archived = list, archivedLoading = false) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(archivedLoading = false) }
                postError(ChatLogic.describeError(e))
            }
        }
    }

    fun restoreSession(workspaceId: String, sessionId: String) {
        viewModelScope.launch {
            try {
                call { sessions.restore(workspaceId, sessionId) }
                _state.update { s -> s.copy(archived = s.archived.filterNot { it.id == sessionId }) }
                refreshGroups()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            }
        }
    }

    // ── Ход агента ───────────────────────────────────────────────────────────

    /**
     * Отправляет сообщение. Для черновика сначала создаёт сессию с выбранными профилем и моделью,
     * затем запускает ход. Ход идёт в области процесса; по завершении перечитывает сессию.
     */
    fun send() {
        val s = _state.value
        val ws = s.workspace ?: return
        if (s.running || (s.sid == null && !s.draft)) return
        val text = s.input.trim()
        if (text.isEmpty() && s.attachments.isEmpty()) return
        val attachments = s.attachments
        val now = System.currentTimeMillis()
        val existingSid = s.sid
        val draftProfile = s.draftProfile
        val draftModel = s.draftModel
        _state.update {
            it.copy(
                input = "",
                attachments = emptyList(),
                running = true,
                error = null,
                timeline = it.timeline + ChatItem.User("sent-$now", text, attachments),
                live = LiveTurn(startedAt = now),
            )
        }
        container.appScope.launch {
            var sid = existingSid
            try {
                if (sid == null) {
                    val created = call {
                        sessions.create(
                            workspaceId = ws.id,
                            profile = draftProfile,
                            provider = draftModel?.providerId,
                            model = draftModel?.modelId,
                        )
                    }
                    sid = created.id
                    _state.update { st ->
                        if (st.sid == null && st.draft && st.workspace?.id == ws.id) {
                            st.copy(sid = created.id, draft = false, meta = created)
                        } else {
                            st
                        }
                    }
                }
                val target = sid
                call { chat.runTurn(ws.id, target, text, attachments) }
                afterTurn(ws.id, target)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                val failed = sid
                _state.update { st ->
                    st.copy(
                        error = ChatLogic.describeError(e),
                        running = if (st.sid == failed) false else st.running,
                    )
                }
                if (failed != null) reloadSession(ws.id, failed, fresh = true)
            }
        }
    }

    fun stop() {
        viewModelScope.launch {
            try {
                call { chat.stop() }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            }
        }
    }

    /**
     * Отвечает на вопрос: по одному вызову на вариант. Ответ помечается локально сразу после успеха;
     * `question_answered` с сервера может прийти позже и даст тот же результат.
     */
    fun answerQuestion(callId: String, answers: List<Pair<String, String>>) {
        viewModelScope.launch {
            for ((itemId, text) in answers) {
                try {
                    call { chat.answer(itemId, text) }
                    answeredItemIds.add(itemId)
                    markLocalAnswer(callId, itemId, text)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    postError(ChatLogic.describeError(e))
                    return@launch
                }
            }
        }
    }

    private fun markLocalAnswer(callId: String, itemId: String, text: String) {
        _state.update { s ->
            val questions = s.live.questions.map { q ->
                if (q.callId != callId) {
                    q
                } else {
                    q.copy(items = q.items.map { entry ->
                        if (entry.item.id == itemId && entry.answer == null) entry.copy(answer = text) else entry
                    })
                }
            }
            s.copy(live = s.live.copy(questions = questions))
        }
    }

    // ── События сокета ───────────────────────────────────────────────────────

    private fun onEnvelope(env: MohEnvelope) {
        if (env.name == MohEnvelope.LAGGED) {
            val current = _state.value
            val sid = current.sid
            val wsId = current.workspace?.id
            if (sid != null && wsId != null) reloadSession(wsId, sid, fresh = false)
            return
        }
        if (env.name != EVENT_NAME) return
        val event = MohEvent.parse(env.payload)
        val sid = _state.value.sid ?: return
        if (event.sid != sid) return
        if (event is MohEvent.Done) {
            _state.update { s ->
                if (s.sid == sid) s.copy(running = false, error = event.error ?: s.error) else s
            }
            val wsId = _state.value.workspace?.id ?: return
            reloadSession(wsId, sid, fresh = true)
            return
        }
        val now = System.currentTimeMillis()
        _state.update { s ->
            if (s.sid != sid) s else s.copy(running = true, live = ChatLogic.reduceLive(s.live, event, now))
        }
    }

    /** Перечитывает сессию в фоне. [fresh] сбрасывает живой ход, потому что история уже полная. */
    private fun reloadSession(workspaceId: String, sid: String, fresh: Boolean) {
        viewModelScope.launch { loadSnapshot(workspaceId, sid, fresh) }
    }

    private suspend fun afterTurn(workspaceId: String, sid: String) {
        _state.update { s -> if (s.sid == sid) s.copy(running = false) else s }
        loadSnapshot(workspaceId, sid, fresh = true)
    }

    private suspend fun loadSnapshot(workspaceId: String, sid: String, fresh: Boolean) {
        try {
            val snap = coroutineScope {
                val blocks = async { call { sessions.load(workspaceId, sid) } }
                val meta = async { soft { call { sessions.list(workspaceId) } }?.firstOrNull { it.id == sid } }
                val metrics = async { soft { call { chat.sessionStats(workspaceId, sid) } } }
                val report = async { soft { call { chat.contextReport(workspaceId, sid) } } }
                Snapshot(blocks.await(), meta.await(), metrics.await(), report.await())
            }
            _state.update { s ->
                if (s.sid != sid) {
                    s
                } else {
                    s.copy(
                        timeline = ChatLogic.timelineFromBlocks(snap.blocks),
                        timelineLoading = false,
                        meta = snap.meta ?: s.meta,
                        metrics = snap.metrics ?: s.metrics,
                        report = snap.report ?: s.report,
                        live = if (fresh) LiveTurn() else s.live,
                    )
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            _state.update { s ->
                if (s.sid == sid) s.copy(timelineLoading = false, error = ChatLogic.describeError(e)) else s
            }
        }
    }

    /** Открытые вопросы сессии: нужны после переподключения и при входе в чат во время хода. */
    private suspend fun loadPendingAsks(sid: String) {
        val asks = soft { call { chat.pendingAsks(sid) } }.orEmpty()
        val open = asks.mapNotNull { ask ->
            val items = ask.items.filter { it.id !in answeredItemIds }
            if (items.isEmpty()) null else LiveQuestion(ask.id, items.map { LiveQuestionItem(item = it) })
        }
        if (open.isEmpty()) return
        _state.update { s ->
            if (s.sid != sid) {
                s
            } else {
                val known = s.live.questions.map { it.callId }.toSet()
                val fresh = open.filter { it.callId !in known }
                if (fresh.isEmpty()) s else s.copy(running = true, live = s.live.copy(questions = s.live.questions + fresh))
            }
        }
    }

    // ── Контекст, план, метрики ──────────────────────────────────────────────

    fun refreshMetrics() {
        val s = _state.value
        val ws = s.workspace ?: return
        val sid = s.sid ?: return
        viewModelScope.launch {
            val metrics = soft { call { chat.sessionStats(ws.id, sid) } }
            val report = soft { call { chat.contextReport(ws.id, sid) } }
            _state.update { st ->
                if (st.sid != sid) st else st.copy(metrics = metrics ?: st.metrics, report = report ?: st.report)
            }
        }
    }

    fun compactNow() {
        val s = _state.value
        val ws = s.workspace ?: return
        val sid = s.sid ?: return
        if (s.compacting) return
        _state.update { it.copy(compacting = true, sheet = null) }
        viewModelScope.launch {
            try {
                call { chat.compact(ws.id, sid) }
                loadSnapshot(ws.id, sid, fresh = false)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            } finally {
                _state.update { it.copy(compacting = false) }
            }
        }
    }

    fun openPlan() {
        val sid = _state.value.sid ?: return
        _state.update { it.copy(sheet = ChatSheet.Plan, plan = PlanLoad(loading = true)) }
        viewModelScope.launch {
            try {
                val response = call { chat.plan(sid) }
                _state.update { it.copy(plan = PlanLoad(loaded = true, plan = response.plan)) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(plan = PlanLoad(error = ChatLogic.describeError(e))) }
            }
        }
    }

    fun openMetric(tile: MetricTile) {
        showSheet(ChatSheet.Metric(tile))
        refreshMetrics()
    }

    fun openContext() {
        showSheet(ChatSheet.Context)
        refreshMetrics()
    }

    // ── Модель и профиль ─────────────────────────────────────────────────────

    fun openModel() {
        showSheet(ChatSheet.Model)
        if (_state.value.settings == null) loadSettings()
    }

    fun openProfile() {
        showSheet(ChatSheet.Profile)
        if (_state.value.profiles.isEmpty()) loadProfiles()
    }

    fun loadSettings() {
        if (_state.value.settingsLoading) return
        _state.update { it.copy(settingsLoading = true, settingsError = null) }
        viewModelScope.launch {
            try {
                val settings = call { settingsRepo.getSettings() }
                _state.update { it.copy(settings = settings, settingsLoading = false) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(settingsLoading = false, settingsError = ChatLogic.describeError(e)) }
            }
        }
    }

    /** Запрашивает список моделей провайдера и обновляет его в локальной копии настроек. */
    fun fetchModels(providerId: String) {
        _state.update { it.copy(settingsLoading = true, settingsError = null) }
        viewModelScope.launch {
            try {
                val models = call { settingsRepo.fetchModels(providerId) }
                _state.update { s ->
                    val settings = s.settings?.let { gs ->
                        gs.copy(providers = gs.providers.map { p -> if (p.id == providerId) p.copy(models = models) else p })
                    }
                    s.copy(settings = settings, settingsLoading = false)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(settingsLoading = false, settingsError = ChatLogic.describeError(e)) }
            }
        }
    }

    fun pickModel(providerId: String, modelId: String) {
        val s = _state.value
        val ws = s.workspace ?: return
        val sid = s.sid
        if (sid == null) {
            _state.update { it.copy(draftModel = DraftModel(providerId, modelId), sheet = null) }
            return
        }
        viewModelScope.launch {
            try {
                call { sessions.setModel(ws.id, sid, providerId, modelId) }
                _state.update { st ->
                    if (st.sid == sid) {
                        st.copy(sheet = null, meta = st.meta?.copy(provider = providerId, model = modelId))
                    } else {
                        st
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            }
        }
    }

    fun loadProfiles() {
        _state.update { it.copy(profilesLoading = true, profilesError = null) }
        viewModelScope.launch {
            try {
                val list = call { profileRepo.list() }
                _state.update { it.copy(profiles = list, profilesLoading = false) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(profilesLoading = false, profilesError = ChatLogic.describeError(e)) }
            }
        }
    }

    /** Профиль меняется только пока в сессии нет сообщений: это проверяет сервер. */
    fun pickProfile(profileId: String) {
        val s = _state.value
        val ws = s.workspace ?: return
        val sid = s.sid
        if (sid == null) {
            _state.update { it.copy(draftProfile = profileId, sheet = null) }
            return
        }
        viewModelScope.launch {
            try {
                call { sessions.setProfile(ws.id, sid, profileId) }
                _state.update { st ->
                    if (st.sid == sid) st.copy(sheet = null, meta = st.meta?.copy(profile = profileId)) else st
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            }
        }
    }

    // ── Ввод, вложения, листы, ошибки ────────────────────────────────────────

    fun setInput(text: String) {
        _state.update { it.copy(input = text) }
    }

    fun addAttachment(attachment: Attachment) {
        _state.update { s ->
            if (s.attachments.size >= AttachmentRules.MAX_ATTACHMENTS) {
                s.copy(error = "Можно прикрепить не больше ${AttachmentRules.MAX_ATTACHMENTS} файлов.")
            } else {
                s.copy(attachments = s.attachments + attachment)
            }
        }
    }

    fun removeAttachment(index: Int) {
        _state.update { s ->
            if (index !in s.attachments.indices) s else s.copy(attachments = s.attachments.filterIndexed { i, _ -> i != index })
        }
    }

    fun showSheet(sheet: ChatSheet?) {
        _state.update { it.copy(sheet = sheet) }
    }

    fun postError(message: String) {
        _state.update { it.copy(error = message) }
    }

    fun dismissError() {
        _state.update { it.copy(error = null) }
    }

    // ── Служебное ────────────────────────────────────────────────────────────

    /** Вызов с проверкой отзыва: при 401 устройство помечается отозванным. */
    private suspend fun <T> call(block: suspend () -> T): T = container.guarded(block)

    /** Вызов, ошибка которого экрану не важна: возвращает null, отмену пробрасывает дальше. */
    private suspend fun <T> soft(block: suspend () -> T): T? = try {
        block()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        null
    }

    companion object {
        private const val EVENT_NAME = "moh://event"

        fun factory(container: AppContainer) = viewModelFactory {
            initializer { ChatViewModel(container) }
        }
    }
}

/** Снимок сессии для показа: блоки истории, мета, метрики и отчёт по контексту. */
private data class Snapshot(
    val blocks: List<Block>,
    val meta: SessionMeta?,
    val metrics: SessionMetrics?,
    val report: ContextReport?,
)
