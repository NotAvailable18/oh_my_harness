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
import com.moh.companion.ui.assistant.VoiceInput
import com.moh.companion.voice.VoiceFormat
import com.moh.companion.voice.WavBuilder
import com.moh.companion.voice.WavRecorder
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import java.util.Base64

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
    private val subagentsRepo = container.subagents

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
                    subagents = emptyList(),
                    error = null,
                    input = "",
                    attachments = emptyList(),
                    sheet = null,
                    draftTeamWork = false,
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
                subagents = if (same) it.subagents else emptyList(),
                error = null,
                input = "",
                attachments = emptyList(),
                sheet = null,
            )
        }
        openJob = viewModelScope.launch {
            loadSnapshot(ws.id, sid, fresh = false)
            loadPendingAsks(sid)
            refreshSubagents(ws.id, sid)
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
                    subagents = emptyList(),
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
        if (s.sid == null && !s.draft) return
        val text = s.input.trim()
        if (text.isEmpty() && s.attachments.isEmpty()) return
        // ход занят — сообщение встаёт в очередь и уходит после его завершения
        if (s.running) {
            enqueueCurrent()
            return
        }
        startTurn(ws, text, s.attachments, s.sid, s.draftProfile, s.draftModel, s.draftTeamWork)
    }

    /** Ставит текущий ввод в очередь (во время хода). */
    fun enqueueCurrent() {
        val s = _state.value
        val text = s.input.trim()
        if (text.isEmpty() && s.attachments.isEmpty()) return
        _state.update { st ->
            st.copy(
                queue = st.queue + QueuedMessage(
                    id = "q-${System.currentTimeMillis()}-${st.queue.size}",
                    text = text,
                    attachments = s.attachments,
                ),
                input = "",
                attachments = emptyList(),
            )
        }
    }

    /** Убирает сообщение из очереди. */
    fun removeQueued(id: String) {
        _state.update { st -> st.copy(queue = st.queue.filter { it.id != id }) }
    }

    /** Отправляет сообщение из очереди немедленно (вне очереди), не дожидаясь конца хода. */
    fun sendNow(item: QueuedMessage) {
        _state.update { st -> st.copy(queue = st.queue.filter { it.id != item.id }) }
        val s = _state.value
        val ws = s.workspace ?: return
        if (s.sid == null && !s.draft) return
        // если ход занят — сначала стоп, потом запуск вне очереди
        if (s.running) {
            viewModelScope.launch {
                try { call { chat.stop() } } catch (_: Exception) {}
                startTurn(ws, item.text, item.attachments, s.sid, s.draftProfile, s.draftModel, s.draftTeamWork)
            }
        } else {
            startTurn(ws, item.text, item.attachments, s.sid, s.draftProfile, s.draftModel, s.draftTeamWork)
        }
    }

    private fun startTurn(
        ws: Workspace,
        text: String,
        attachments: List<Attachment>,
        existingSid: String?,
        draftProfile: String?,
        draftModel: DraftModel?,
        draftTeamWork: Boolean,
    ) {
        val now = System.currentTimeMillis()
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
                    if (draftTeamWork) {
                        // галка черновика применяется после создания сессии
                        soft { call { sessions.setSessionSubagents(ws.id, created.id, true) } }
                    }
                    _state.update { st ->
                        if (st.sid == null && st.draft && st.workspace?.id == ws.id) {
                            st.copy(
                                sid = created.id,
                                draft = false,
                                meta = if (draftTeamWork) created.copy(subagents = true) else created,
                                draftTeamWork = false,
                            )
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
            val elements = s.live.elements.map { el ->
                if (el is LiveElement.Question && el.callId == callId) {
                    el.copy(items = el.items.map { entry ->
                        if (entry.item.id == itemId && entry.answer == null) entry.copy(answer = text) else entry
                    })
                } else {
                    el
                }
            }
            s.copy(live = s.live.copy(elements = elements))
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
            refreshSubagents(wsId, sid)
            // очередь: следующее сообщение уходит сразу после завершения хода
            viewModelScope.launch {
                val item = _state.value.queue.firstOrNull() ?: return@launch
                _state.update { st -> st.copy(queue = st.queue.drop(1)) }
                val cur = _state.value
                val ws = cur.workspace ?: return@launch
                if (cur.running) return@launch
                startTurn(ws, item.text, item.attachments, cur.sid, cur.draftProfile, cur.draftModel, cur.draftTeamWork)
            }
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
                if (fresh.isEmpty()) {
                    s
                } else {
                    s.copy(
                        running = true,
                        live = s.live.copy(
                            elements = s.live.elements + fresh.map { ask ->
                                LiveElement.Question("question-${ask.callId}", ask.callId, ask.items)
                            },
                        ),
                    )
                }
            }
        }
    }

    /**
     * Субагенты открытой сессии (делегаты, породённые spawn_subagent).
     * Ошибку молча пропускаем: полоска вспомогательная, экран «Суб-агенты» опрашивает реестр сам.
     */
    private fun refreshSubagents(workspaceId: String, sid: String) {
        viewModelScope.launch {
            val list = soft { call { subagentsRepo.list(workspaceId) } }.orEmpty()
            val mine = list.filter { it.parentSession == sid }
            _state.update { s -> if (s.sid == sid) s.copy(subagents = mine) else s }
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

    /** Настройки нужны композеру (пикер раздумий, режим микрофона): грузить, если ещё не загружены. */
    fun ensureSettings() {
        val s = _state.value
        if (s.settings == null && !s.settingsLoading) loadSettings()
    }

    fun loadSettings() {
        if (_state.value.settingsLoading) return
        _state.update { it.copy(settingsLoading = true, settingsError = null) }
        viewModelScope.launch {
            try {
                val settings = call { settingsRepo.getSettings() }
                // сырые настройки нужны пикеру раздумий: правим reasoning_selected, не теряя поля
                val raw = soft { call { settingsRepo.getSettingsRaw() } }
                _state.update { it.copy(settings = settings, settingsRaw = raw, settingsLoading = false) }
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

    // ── Командная работа, раздумья, микрофон ────────────────────────────────

    /**
     * Галка «командная работа»: у сессии — флаг мета-строки (сервер), у черновика —
     * локальное состояние, применится при создании сессии в [send].
     */
    fun toggleTeamWork() {
        val s = _state.value
        val ws = s.workspace ?: return
        val next = !s.teamWorkOn
        val sid = s.sid
        if (sid == null) {
            _state.update { it.copy(draftTeamWork = next) }
            return
        }
        viewModelScope.launch {
            try {
                call { sessions.setSessionSubagents(ws.id, sid, next) }
                _state.update { st -> if (st.sid == sid) st.copy(meta = st.meta?.copy(subagents = next)) else st }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            }
        }
    }

    /** Снимок пикера раздумий для композера (молния/мозг + уровни активной модели). */
    fun reasoningPicker(): ReasoningPicker {
        val s = _state.value
        val raw = s.settingsRaw ?: return ChatLogic.reasoningPicker(null, null, null).copy(fallback = s.settings?.reasoningMode)
        val (pid, mid) = currentModelIds(s, raw)
        return ChatLogic.reasoningPicker(raw, pid, mid)
    }

    /** Ставит уровень раздумий активной модели; null — «авто» (решает модель). */
    fun setReasoningLevel(level: String?) = editModelSettings { raw, pid, mid ->
        ChatLogic.withReasoningSelected(raw, pid, mid, level)
    }

    /** Вкл/выкл раздумий активной модели целиком (выкл — уровень «off»). */
    fun setReasoningEnabled(on: Boolean) = editModelSettings { raw, pid, mid ->
        ChatLogic.withReasoningEnabled(raw, pid, mid, on)
    }

    /** Активная модель: мета сессии → черновик → настройки → первый провайдер в raw. */
    private fun currentModelIds(s: ChatUiState, raw: JsonObject): Pair<String?, String?> {
        val pid = s.meta?.provider ?: s.draftModel?.providerId ?: s.settings?.activeProvider?.takeIf { it.isNotBlank() }
        val mid = s.meta?.model ?: s.draftModel?.modelId ?: s.settings?.selectedModel
        return ChatLogic.reasoningTargets(raw, pid, mid)
    }

    private fun editModelSettings(edit: (JsonObject, String, String) -> JsonObject) {
        viewModelScope.launch {
            val s = _state.value
            val raw = s.settingsRaw ?: soft { call { settingsRepo.getSettingsRaw() } }
            if (raw == null) {
                postError("Настройки не загружены. Проверьте связь с ПК.")
                return@launch
            }
            val (pid, mid) = currentModelIds(s, raw)
            if (pid == null || mid == null) {
                postError("Сначала выберите модель в шапке чата.")
                return@launch
            }
            try {
                val next = edit(raw, pid, mid)
                call { settingsRepo.saveSettings(next) }
                // перечитываем: сервер мог нормализовать поля
                val rawOut = soft { call { settingsRepo.getSettingsRaw() } } ?: next
                val typed = soft { call { settingsRepo.getSettings() } }
                _state.update { st -> st.copy(settingsRaw = rawOut, settings = typed ?: st.settings) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                postError(ChatLogic.describeError(e))
            }
        }
    }

    private var recorder: WavRecorder? = null
    private var ticker: Job? = null

    /** Запись начата. Разрешение RECORD_AUDIO проверяет UI до вызова. */
    fun startRecording() {
        val s = _state.value
        if (recorder != null || s.recording) return
        val rec = WavRecorder(viewModelScope)
        try {
            rec.start()
        } catch (e: Exception) {
            postError("Микрофон недоступен: ${e.message ?: "неизвестная ошибка"}")
            return
        }
        recorder = rec
        val startedAt = System.currentTimeMillis()
        _state.update { it.copy(recording = true, recordSeconds = 0, error = null) }
        ticker = viewModelScope.launch {
            while (isActive) {
                delay(1000)
                val seconds = ((System.currentTimeMillis() - startedAt) / 1000L).toInt()
                _state.update { st -> st.copy(recordSeconds = seconds) }
                if (seconds >= VoiceFormat.MAX_SECONDS) {
                    stopRecording()
                    break
                }
            }
        }
    }

    /**
     * Запись закончена. Режим «insert» — расшифровка в поле ввода (текст можно поправить),
     * иначе WAV уходит вложением к сообщению.
     */
    fun stopRecording(cancelled: Boolean = false) {
        val rec = recorder ?: return
        recorder = null
        ticker?.cancel()
        ticker = null
        _state.update { it.copy(recording = false, recordSeconds = 0) }
        viewModelScope.launch {
            val pcm = rec.stop()
            if (cancelled) return@launch
            if (VoiceInput.isTooShort(pcm.size)) {
                postError("Запись слишком короткая. Удерживайте кнопку дольше.")
                return@launch
            }
            val wavBase64 = Base64.getEncoder().encodeToString(WavBuilder.build(pcm))
            val mode = _state.value.settings?.stt?.mode ?: "insert"
            if (mode == "insert") {
                try {
                    val result = call { container.voice.transcribe(wavBase64) }
                    _state.update { st ->
                        st.copy(input = if (st.input.isBlank()) result.text.trim() else st.input.trimEnd() + "\n" + result.text.trim())
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    postError(ChatLogic.describeError(e))
                }
            } else {
                addAttachment(
                    Attachment(
                        kind = "audio",
                        name = "voice-${System.currentTimeMillis()}.wav",
                        mime = "audio/wav",
                        size = wavBase64.length.toLong(),
                        data = wavBase64,
                    ),
                )
            }
        }
    }

    fun reportMicDenied() {
        postError("Нет доступа к микрофону. Разрешите его в настройках телефона.")
    }

    override fun onCleared() {
        ticker?.cancel()
        recorder?.abort()
        recorder = null
        super.onCleared()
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
