package com.moh.companion.ui.profiles

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.moh.companion.AppContainer
import com.moh.companion.net.dto.Profile
import com.moh.companion.ui.tasks.humanError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Панель поверх списка: просмотр встроенного профиля или редактор (новый, правка, копия). */
sealed interface ProfilePanel {
    data class View(val profileId: String) : ProfilePanel

    /** seed — стартовый черновик (для копии). null — взять из профиля с таким id или пустой. */
    data class Edit(val profileId: String, val seed: ProfileDraft?) : ProfilePanel
}

data class ProfilesUiState(
    val loading: Boolean = true,
    val error: String? = null,
    val profiles: List<Profile> = emptyList(),
    val panel: ProfilePanel? = null,
    val saving: Boolean = false,
    val editorError: String? = null,
    val confirmDelete: Profile? = null,
    val busy: Boolean = false,
    val message: String? = null,
) {
    fun profileById(id: String): Profile? = profiles.firstOrNull { it.id == id }
}

/** Профили агента: список, просмотр встроенных, создание и правка пользовательских, удаление. */
class ProfilesViewModel(private val container: AppContainer) : ViewModel() {
    private val _state = MutableStateFlow(ProfilesUiState())
    val state: StateFlow<ProfilesUiState> = _state.asStateFlow()

    init {
        refresh()
    }

    fun refresh() {
        viewModelScope.launch {
            try {
                val list = container.guarded { container.profiles.list() }
                _state.update { it.copy(loading = false, error = null, profiles = list) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(loading = false, error = e.humanError()) }
            }
        }
    }

    fun consumeMessage() {
        _state.update { it.copy(message = null) }
    }

    /** Встроенный профиль открываем только на просмотр, пользовательский — в редакторе. */
    fun openProfile(profile: Profile) {
        val panel = if (profile.builtin) {
            ProfilePanel.View(profile.id)
        } else {
            ProfilePanel.Edit(profile.id, seed = null)
        }
        _state.update { it.copy(panel = panel, editorError = null) }
    }

    fun startCreate(nowMillis: Long = System.currentTimeMillis()) {
        _state.update {
            it.copy(panel = ProfilePanel.Edit(newProfileId(nowMillis), seed = null), editorError = null)
        }
    }

    /** Копия встроенного профиля как пользовательского: редактор с заполненными полями и новым id. */
    fun startCopy(profile: Profile, nowMillis: Long = System.currentTimeMillis()) {
        val seed = profile.toDraft().copy(name = "${profile.name} (копия)")
        _state.update {
            it.copy(panel = ProfilePanel.Edit(newProfileId(nowMillis), seed = seed), editorError = null)
        }
    }

    fun closePanel() {
        _state.update { it.copy(panel = null, editorError = null) }
    }

    fun save(draft: ProfileDraft, profileId: String) {
        if (!draft.canSave) {
            _state.update { it.copy(editorError = "Укажите название профиля") }
            return
        }
        _state.update { it.copy(saving = true, editorError = null) }
        viewModelScope.launch {
            try {
                container.guarded { container.profiles.save(draft.toProfile(profileId)) }
                _state.update { it.copy(saving = false, panel = null, message = "Профиль сохранён") }
                refresh()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(saving = false, editorError = e.humanError()) }
            }
        }
    }

    fun askDelete(profile: Profile) {
        if (!canDelete(profile)) return
        _state.update { it.copy(confirmDelete = profile) }
    }

    fun cancelDelete() {
        _state.update { it.copy(confirmDelete = null) }
    }

    fun confirmDelete() {
        val profile = _state.value.confirmDelete ?: return
        _state.update { it.copy(confirmDelete = null, busy = true) }
        viewModelScope.launch {
            val text: String = try {
                container.guarded { container.profiles.delete(profile.id) }
                _state.update { s ->
                    val editing = ProfilePanel.Edit(profile.id, null)
                    val viewing = ProfilePanel.View(profile.id)
                    s.copy(panel = if (s.panel == editing || s.panel == viewing) null else s.panel)
                }
                "Профиль «${profile.name}» удалён"
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                e.humanError()
            }
            _state.update { it.copy(busy = false, message = text) }
            refresh()
        }
    }
}
