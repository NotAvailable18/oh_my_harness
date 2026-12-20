package com.moh.companion.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.moh.companion.AppContainer
import com.moh.companion.data.SettingsRepository
import com.moh.companion.data.local.ThemeMode
import com.moh.companion.net.dto.AppCfg
import com.moh.companion.net.dto.GuiSettings
import com.moh.companion.net.dto.Profile
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** Короткое сообщение для Snackbar. Новый id означает новое сообщение, даже с тем же текстом. */
data class UiNote(val id: Long, val text: String, val isError: Boolean = false)

/** Открытый редактор провайдера. Изменения попадают в черновик только по «Готово». */
data class ProviderEditorState(
    val form: ProviderForm,
    /** Пока пользователь сам не правил ID, он следует за именем (только для нового провайдера). */
    val idTouched: Boolean = false,
    val error: String? = null,
)

/** Диалоги экрана настроек. Редактор провайдера — отдельное состояние [ProviderEditorState]. */
sealed interface SettingsDialog {
    data object DefaultModel : SettingsDialog
    data object Profile : SettingsDialog
    data object LeaveUnsaved : SettingsDialog
}

/**
 * Состояние экрана настроек. [draft] — сырой объект настроек, который редактирует пользователь;
 * [saved] — то, что сейчас лежит на ПК. [dirty] = draft отличается от saved.
 */
data class SettingsUiState(
    val loading: Boolean = true,
    val loadError: String? = null,
    val saving: Boolean = false,
    val draft: JsonObject? = null,
    val saved: JsonObject? = null,
    val settings: GuiSettings? = null,
    val profiles: List<Profile> = emptyList(),
    val appCfg: AppCfg? = null,
    val themeMode: ThemeMode = ThemeMode.SYSTEM,
    val fetchingIds: Set<String> = emptySet(),
    val editor: ProviderEditorState? = null,
    val dialog: SettingsDialog? = null,
    val note: UiNote? = null,
) {
    val dirty: Boolean get() = draft != null && draft != saved
}

/**
 * Экран «Настройки» (ui-mobile SettingsTab как ориентир). Правки копятся в черновике,
 * «Сохранить» записывает весь объект. Исключение: «Загрузить модели» сохраняет черновик сам,
 * потому что сервер берёт провайдера из settings.json, как и десктоп.
 */
class SettingsViewModel(private val container: AppContainer) : ViewModel() {
    private val repo: SettingsRepository = container.settings

    /** Все записи и загрузки идут по одной, чтобы не перетирать друг друга. */
    private val writeLock = Mutex()
    private val _state = MutableStateFlow(SettingsUiState())
    val state: StateFlow<SettingsUiState> = _state.asStateFlow()
    private var noteSeq = 0L

    init {
        viewModelScope.launch {
            container.themePrefs.flow.collect { mode -> _state.update { it.copy(themeMode = mode) } }
        }
        reload()
    }

    private fun newNote(text: String, isError: Boolean = false): UiNote = UiNote(++noteSeq, text, isError)

    /** Перечитывает настройки, профили и конфиг приложения. Черновик заменяется. */
    fun reload() {
        viewModelScope.launch {
            writeLock.withLock {
                _state.update { it.copy(loading = true, loadError = null) }
                try {
                    val loaded = container.guarded {
                        coroutineScope {
                            val raw = async { repo.getSettingsRaw() }
                            val profiles = async { container.profiles.list() }
                            val cfg = async { repo.appCfg() }
                            SettingsSnapshot(raw.await(), profiles.await(), cfg.await())
                        }
                    }
                    val typed = decodeSettingsOrNull(loaded.raw)
                    _state.update { st ->
                        st.copy(
                            loading = false,
                            loadError = if (typed == null) "Не удалось прочитать настройки с ПК." else null,
                            draft = loaded.raw,
                            saved = loaded.raw,
                            settings = typed,
                            profiles = loaded.profiles,
                            appCfg = loaded.appCfg,
                        )
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    val text = settingsErrorText(e)
                    _state.update { st -> st.copy(loading = false, loadError = text, note = newNote(text, true)) }
                }
            }
        }
    }

    /** Записывает весь черновик на ПК. [onSaved] вызывается после успешной записи (например, для выхода). */
    fun save(onSaved: () -> Unit = {}) {
        viewModelScope.launch {
            writeLock.withLock {
                val snapshot = _state.value.draft ?: return@withLock
                val normalized = normalizeForSave(snapshot)
                _state.update { it.copy(saving = true) }
                try {
                    container.guarded { repo.saveSettings(normalized) }
                    _state.update { st ->
                        val draft = if (st.draft == snapshot) normalized else st.draft
                        st.copy(
                            saving = false,
                            draft = draft,
                            settings = draft?.let { decodeSettingsOrNull(it) },
                            saved = normalized,
                            note = newNote("Настройки сохранены"),
                        )
                    }
                    onSaved()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    _state.update { st -> st.copy(saving = false, note = newNote(settingsErrorText(e), true)) }
                }
            }
        }
    }

    // ---- Общие настройки ----

    private fun edit(transform: (JsonObject) -> JsonObject) {
        _state.update { st ->
            val current = st.draft ?: return@update st
            val next = transform(current)
            st.copy(draft = next, settings = decodeSettingsOrNull(next))
        }
    }

    fun setTopBoolean(key: String, value: Boolean) = edit { it.withValue(key, JsonPrimitive(value)) }

    fun setTopNumber(key: String, value: Long) = edit { it.withValue(key, JsonPrimitive(value)) }

    fun setTopText(key: String, value: String?) = edit { it.withValue(key, jsonOrNull(value)) }

    fun setSttBoolean(key: String, value: Boolean) = edit { it.setSttValue(key, JsonPrimitive(value)) }

    fun setSttNumber(key: String, value: Long) = edit { it.setSttValue(key, JsonPrimitive(value)) }

    fun setSttText(key: String, value: String) = edit { it.setSttValue(key, JsonPrimitive(value)) }

    /** Модель по умолчанию для всех чатов (null — авто). */
    fun setDefaultModel(modelId: String?) = edit { it.withValue("selected_model", jsonOrNull(modelId)) }

    fun setActiveProvider(providerId: String) = edit { it.withValue("active_provider", JsonPrimitive(providerId)) }

    fun setDefaultProfile(profileId: String) = edit { it.withValue("profile_id", JsonPrimitive(profileId)) }

    fun setThemeMode(mode: ThemeMode) {
        viewModelScope.launch { container.themePrefs.set(mode) }
    }

    fun openDialog(dialog: SettingsDialog) = _state.update { it.copy(dialog = dialog) }

    fun closeDialog() = _state.update { it.copy(dialog = null) }

    // ---- Провайдеры: список и загрузка моделей ----

    /** «Загрузить модели» у провайдера из списка. */
    fun fetchModels(providerId: String) = runFetch(providerId, applyForm = null)

    // ---- Редактор провайдера ----

    fun openNewProvider() = _state.update { it.copy(editor = ProviderEditorState(form = ProviderForm())) }

    fun openProvider(providerId: String) {
        val provider = _state.value.draft?.providerObjects()?.firstOrNull { it.str("id") == providerId } ?: return
        _state.update { it.copy(editor = ProviderEditorState(form = providerFormOf(provider), idTouched = true)) }
    }

    fun closeEditor() = _state.update { it.copy(editor = null) }

    private fun updateEditor(transform: (ProviderEditorState) -> ProviderEditorState) {
        _state.update { st ->
            val editor = st.editor ?: return@update st
            st.copy(editor = transform(editor).copy(error = null))
        }
    }

    private fun setEditorError(message: String?) {
        _state.update { st -> st.copy(editor = st.editor?.copy(error = message)) }
    }

    fun editorSetName(name: String) = updateEditor { ed ->
        val form = ed.form.copy(name = name)
        ed.copy(form = if (form.isNew && !ed.idTouched) form.copy(id = slugifyProviderId(name)) else form)
    }

    fun editorSetId(id: String) = updateEditor { ed ->
        ed.copy(form = ed.form.copy(id = id.trim().lowercase()), idTouched = true)
    }

    fun editorUpdate(transform: (ProviderForm) -> ProviderForm) = updateEditor { ed -> ed.copy(form = transform(ed.form)) }

    /** Шаблон для нового провайдера: имя, адрес, протокол, переменная или ключ. ID делаем уникальным. */
    fun editorApplyPreset(preset: ProviderPreset) = updateEditor { ed ->
        val taken = _state.value.draft?.providerIds().orEmpty()
        ed.copy(
            form = ed.form.applyPreset(preset).copy(id = uniqueProviderId(preset.id, taken)),
            idTouched = true,
        )
    }

    fun editorSelectModel(modelId: String?) = editorUpdate { it.copy(selectedModel = modelId) }

    fun editorAddModel(modelId: String) {
        val id = modelId.trim()
        if (id.isEmpty()) return
        editorUpdate { f ->
            f.copy(models = f.models.withManualModel(id), selectedModel = f.selectedModel ?: id)
        }
    }

    fun editorRemoveModel(modelId: String) = editorUpdate { f ->
        val models = f.models.withoutModel(modelId)
        f.copy(models = models, selectedModel = fixProviderSelection(models, f.selectedModel))
    }

    /** «Готово»: применяет форму к черновику. На ПК пока не пишет; для этого нужно «Сохранить». */
    fun saveEditor() {
        val st = _state.value
        val editor = st.editor ?: return
        val draft = st.draft ?: return
        val error = validateProviderForm(editor.form, draft.providerIds())
        if (error != null) {
            setEditorError(error)
            return
        }
        _state.update { cur ->
            val base = cur.draft ?: return@update cur
            val next = base.upsertProvider(editor.form)
            cur.copy(
                draft = next,
                settings = decodeSettingsOrNull(next),
                editor = null,
                note = newNote("Провайдер «${editor.form.name.trim()}» обновлён. Нажмите «Сохранить»."),
            )
        }
    }

    /** Загрузка моделей из редактора. Текущая форма сначала записывается, потому что ПК читает провайдера с диска. */
    fun fetchModelsForEditor() {
        val st = _state.value
        val editor = st.editor ?: return
        val draft = st.draft ?: return
        val error = validateProviderForm(editor.form, draft.providerIds())
        if (error != null) {
            setEditorError(error)
            return
        }
        runFetch(editor.form.id, applyForm = editor.form)
    }

    /** Удаление только у провайдеров типа custom (как в десктопе). */
    fun deleteProvider(providerId: String) {
        _state.update { st ->
            val draft = st.draft ?: return@update st
            val provider = draft.providerObjects().firstOrNull { it.str("id") == providerId } ?: return@update st
            if (provider.str("kind") != "custom") return@update st
            val next = draft.removeProvider(providerId)
            st.copy(
                draft = next,
                settings = decodeSettingsOrNull(next),
                editor = st.editor?.takeIf { it.form.id != providerId },
                dialog = null,
                note = newNote("Провайдер удалён. Нажмите «Сохранить»."),
            )
        }
    }

    /**
     * Общий путь загрузки моделей. Порядок: записать черновик (и форму, если она передана),
     * вызвать fetch_models, зеркалить результат в черновик и в «сохранённое».
     */
    private fun runFetch(providerId: String, applyForm: ProviderForm?) {
        viewModelScope.launch {
            writeLock.withLock {
                val base = _state.value.draft ?: return@withLock
                val toSave = if (applyForm != null) base.upsertProvider(applyForm) else base
                _state.update { it.copy(fetchingIds = it.fetchingIds + providerId) }
                try {
                    container.guarded { repo.saveSettings(toSave) }
                    _state.update { st ->
                        val draft = if (applyForm != null) st.draft?.upsertProvider(applyForm) else st.draft
                        st.copy(draft = draft, settings = draft?.let { decodeSettingsOrNull(it) }, saved = toSave)
                    }
                    val models: JsonArray = container.guarded { repo.fetchModelsRaw(providerId) }
                    val count = models.modelRows().size
                    _state.update { st ->
                        val draft = st.draft?.mirrorFetchedModels(providerId, models)
                        val editor = st.editor?.let { ed ->
                            if (ed.form.id == providerId) {
                                ed.copy(
                                    form = ed.form.copy(
                                        models = models,
                                        selectedModel = fixProviderSelection(models, ed.form.selectedModel),
                                    ),
                                )
                            } else {
                                ed
                            }
                        }
                        st.copy(
                            draft = draft,
                            settings = draft?.let { decodeSettingsOrNull(it) },
                            saved = toSave.mirrorFetchedModels(providerId, models),
                            fetchingIds = st.fetchingIds - providerId,
                            editor = editor,
                            note = newNote("Загружено моделей: $count"),
                        )
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    _state.update { st ->
                        st.copy(fetchingIds = st.fetchingIds - providerId, note = newNote(settingsErrorText(e), true))
                    }
                }
            }
        }
    }

    private class SettingsSnapshot(val raw: JsonObject, val profiles: List<Profile>, val appCfg: AppCfg)
}
