package com.moh.companion.ui.assistant

import android.content.Context
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.moh.companion.AppContainer
import com.moh.companion.net.MohEnvelope
import com.moh.companion.net.dto.AppCfg
import com.moh.companion.net.dto.SecretaryMessage
import com.moh.companion.voice.AudioContainer
import com.moh.companion.voice.AudioPlayer
import com.moh.companion.voice.TtsTempFiles
import com.moh.companion.voice.VoicePrefs
import com.moh.companion.voice.WavBuilder
import com.moh.companion.voice.WavRecorder
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.util.Base64

/** Состояние вкладки «Ассистент». Неизменяемый снимок для Compose. */
data class AssistantUiState(
    val messages: List<SecretaryMessage> = emptyList(),
    val loading: Boolean = true,
    /** Сообщение пользователя, которое уже отправлено, но ещё не видно в журнале. */
    val pendingUser: String? = null,
    /** Текст ответа, который пришёл дельтами и ещё не записан в журнал. */
    val stream: String = "",
    val running: Boolean = false,
    val input: String = "",
    val error: String? = null,
    val stt: SttAvailability = SttAvailability.Checking,
    val cfg: AppCfg? = null,
    /** Локальный тумблер озвучки этого телефона. */
    val ttsOn: Boolean = true,
    val recording: Boolean = false,
    val recordSeconds: Int = 0,
    val transcribing: Boolean = false,
    val confirmClear: Boolean = false,
) {
    val ttsEffective: Boolean get() = VoiceGate.ttsEnabled(ttsOn, cfg)
    val canSend: Boolean get() = input.isNotBlank() && !running && !recording && !transcribing
    val canRecord: Boolean get() = stt is SttAvailability.Available && !running && !recording && !transcribing
}

/**
 * Ассистент (секретарь, scope = mobile). Ответы приходят событиями, журнал перечитывается по их концу.
 * Голос: удержание кнопки → WAV → stt_transcribe → текст в поле или сразу в чат (настройка ПК).
 * Озвучка: tts_audio с scope = mobile, воспроизведение через Media3.
 */
class AssistantViewModel(
    private val container: AppContainer,
    context: Context,
) : ViewModel() {
    private val voicePrefs = VoicePrefs(context)
    private val files = TtsTempFiles(File(context.cacheDir, "tts"))
    private val player = AudioPlayer(context, onError = ::onPlayerError)

    private val _state = MutableStateFlow(AssistantUiState(ttsOn = voicePrefs.ttsOn))
    val state: StateFlow<AssistantUiState> = _state.asStateFlow()

    private var recorder: WavRecorder? = null
    private var ticker: Job? = null

    /** Последний звук, который уже играли. Нужен, чтобы не проиграть один и тот же ответ дважды (событие и ответ tts_speak). */
    private var lastPlayed: String? = null

    init {
        viewModelScope.launch { container.socket.events.collect { env -> onEnvelope(env) } }
        viewModelScope.launch(Dispatchers.IO) { files.purgeOlderThan(PURGE_AGE_MS) }
    }

    /** Перечитывает журнал, доступность STT и конфиг ПК. Вызывается при открытии вкладки. */
    fun refresh() {
        viewModelScope.launch { loadMessages(clearPending = false) }
        viewModelScope.launch { loadStt() }
        viewModelScope.launch { loadConfig() }
    }

    fun setInput(text: String) {
        _state.update { it.copy(input = text) }
    }

    fun send() {
        val s = _state.value
        if (!s.canSend) return
        startTurn(s.input.trim(), clearInput = true)
    }

    fun setConfirmClear(show: Boolean) {
        _state.update { it.copy(confirmClear = show) }
    }

    fun clearHistory() {
        _state.update { it.copy(confirmClear = false) }
        viewModelScope.launch {
            call { container.assistant.clearHistory() }
                .onSuccess { _state.update { it.copy(messages = emptyList(), stream = "", pendingUser = null) } }
                .onFailure { e -> setError(e.userMessage()) }
        }
    }

    fun setTtsOn(on: Boolean) {
        voicePrefs.ttsOn = on
        _state.update { it.copy(ttsOn = on) }
        if (!on) player.stop()
    }

    /** Озвучить ответ: tts_speak. Звук приходит и событием, и в ответе, но играет только один раз. */
    fun speak(text: String) {
        if (!_state.value.ttsEffective) {
            setError("Озвучка выключена на телефоне или на ПК.")
            return
        }
        viewModelScope.launch {
            call { container.voice.speak(text) }
                .onSuccess { data ->
                    if (data.isNullOrEmpty()) {
                        setError("ПК не вернул аудио: озвучка выключена на ПК.")
                    } else if (data != lastPlayed) {
                        play(data)
                    }
                }
                .onFailure { e -> setError(e.userMessage()) }
        }
    }

    fun dismissError() {
        _state.update { it.copy(error = null) }
    }

    /** Удержание начато. Разрешение RECORD_AUDIO проверяет UI до вызова. */
    fun startVoice() {
        val s = _state.value
        if (recorder != null || s.recording || s.transcribing || s.running) return
        val stt = s.stt
        if (stt !is SttAvailability.Available) {
            setError(
                if (stt is SttAvailability.Unavailable) "Распознавание недоступно: ${stt.reason}"
                else "Проверяем распознавание, попробуйте через секунду.",
            )
            return
        }
        val rec = WavRecorder(viewModelScope)
        try {
            rec.start()
        } catch (e: Exception) {
            setError("Микрофон недоступен: ${e.message ?: "неизвестная ошибка"}")
            return
        }
        recorder = rec
        val startedAt = System.currentTimeMillis()
        _state.update { it.copy(recording = true, recordSeconds = 0, error = null) }
        ticker = viewModelScope.launch {
            while (true) {
                delay(TICK_MS)
                val seconds = ((System.currentTimeMillis() - startedAt) / 1000L).toInt()
                _state.update { it.copy(recordSeconds = seconds) }
            }
        }
    }

    /** Удержание закончено. [cancelled] = true отбрасывает запись (жест прерван). */
    fun stopVoice(cancelled: Boolean) {
        val rec = recorder ?: return
        recorder = null
        ticker?.cancel()
        ticker = null
        _state.update { it.copy(recording = false, recordSeconds = 0, transcribing = !cancelled) }
        viewModelScope.launch {
            val pcm = rec.stop()
            if (cancelled) return@launch
            if (VoiceInput.isTooShort(pcm.size)) {
                _state.update { it.copy(transcribing = false, error = "Запись слишком короткая. Удерживайте кнопку дольше.") }
                return@launch
            }
            val wavBase64 = Base64.getEncoder().encodeToString(WavBuilder.build(pcm))
            call { container.voice.transcribe(wavBase64) }
                .onSuccess { result -> onTranscript(result.text) }
                .onFailure { e -> _state.update { it.copy(transcribing = false, error = e.userMessage()) } }
        }
    }

    fun reportMicDenied() {
        setError("Нет доступа к микрофону. Разрешите его в настройках телефона.")
    }

    override fun onCleared() {
        ticker?.cancel()
        recorder?.abort()
        recorder = null
        player.release()
        super.onCleared()
    }

    private fun onEnvelope(env: MohEnvelope) {
        when (env.name) {
            MohEnvelope.LAGGED -> viewModelScope.launch { loadMessages(clearPending = false) }
            SECRETARY_EVENT -> AssistantFrames.parseSecretary(env.payload)?.let { onSecretary(it) }
            TTS_EVENT -> AssistantFrames.parseTts(env.payload)?.let { onTts(it) }
        }
    }

    private fun onSecretary(frame: SecretaryFrame) {
        if (frame.scope != SECRETARY_SCOPE) return
        when (frame) {
            is SecretaryFrame.Message -> viewModelScope.launch { loadMessages(clearPending = true) }
            is SecretaryFrame.Delta -> _state.update { it.copy(stream = it.stream + frame.text) }
            is SecretaryFrame.Done -> {
                _state.update { it.copy(running = false, stream = "", error = frame.error ?: it.error) }
                viewModelScope.launch { loadMessages(clearPending = true) }
            }
            is SecretaryFrame.Other -> Unit
        }
    }

    private fun onTts(frame: TtsFrame) {
        if (frame.scope != SECRETARY_SCOPE) return
        val error = frame.error
        if (error != null) {
            setError("Озвучка: $error")
            return
        }
        val data = frame.data ?: return
        if (!_state.value.ttsEffective || data == lastPlayed) return
        play(data)
    }

    private fun startTurn(text: String, clearInput: Boolean) {
        _state.update {
            it.copy(
                input = if (clearInput) "" else it.input,
                running = true,
                stream = "",
                pendingUser = text,
                error = null,
            )
        }
        viewModelScope.launch {
            val tts = _state.value.ttsEffective
            val sent = call { container.assistant.send(text, tts = tts) }
            sent.onFailure { e ->
                // ход не начался: вернуть текст в поле, чтобы не набирать заново
                _state.update { s -> s.copy(error = e.userMessage(), input = if (s.input.isEmpty()) text else s.input) }
            }
            _state.update { it.copy(running = false, stream = "") }
            loadMessages(clearPending = true)
            _state.update { it.copy(pendingUser = null) }
        }
    }

    private fun onTranscript(raw: String) {
        val text = raw.trim()
        _state.update { it.copy(transcribing = false) }
        if (text.isEmpty()) {
            setError("Речь не распознана. Попробуйте ещё раз.")
            return
        }
        if (_state.value.cfg?.secretaryAutoSendVoice == true) {
            startTurn(text, clearInput = false)
        } else {
            _state.update { it.copy(input = VoiceInput.appendTranscript(it.input, text)) }
        }
    }

    /** Воспроизведение: звук пишется во временный файл, прежние файлы удаляются. Вызывается из главного потока. */
    private fun play(base64: String) {
        lastPlayed = base64
        player.stop()
        viewModelScope.launch {
            val prepared = withContext(Dispatchers.IO) { prepareAudio(base64) }
            if (prepared == null) {
                lastPlayed = null
                setError("Озвучка: не удалось прочитать аудио.")
            } else {
                player.play(prepared.file, prepared.container)
            }
        }
    }

    private fun prepareAudio(base64: String): PreparedAudio? = try {
        val bytes = Base64.getDecoder().decode(base64)
        val container = AudioContainer.sniff(bytes)
        PreparedAudio(files.write(bytes, container), container)
    } catch (e: IllegalArgumentException) {
        null
    } catch (e: IOException) {
        null
    }

    private fun onPlayerError(message: String) {
        _state.update { it.copy(error = "Озвучка: $message") }
    }

    private suspend fun loadMessages(clearPending: Boolean) {
        call { container.assistant.messages(LIMIT) }
            .onSuccess { list ->
                _state.update { s ->
                    s.copy(messages = list, loading = false, pendingUser = if (clearPending) null else s.pendingUser)
                }
            }
            .onFailure { e -> _state.update { s -> s.copy(loading = false, error = e.userMessage()) } }
    }

    private suspend fun loadStt() {
        call { container.voice.sttStatus() }
            .onSuccess { status -> _state.update { it.copy(stt = SttAvailability.from(status)) } }
            .onFailure { e -> _state.update { it.copy(stt = SttAvailability.Unavailable(e.userMessage())) } }
    }

    private suspend fun loadConfig() {
        call { container.voice.appConfig() }
            .onSuccess { cfg -> _state.update { it.copy(cfg = cfg) } }
            .onFailure { e -> setError(e.userMessage()) }
    }

    private fun setError(text: String) {
        _state.update { it.copy(error = text) }
    }

    /** Вызов с переводом исключений в Result. Отмена корутины пробрасывается. 401 отмечает отзыв в контейнере. */
    private suspend fun <T> call(block: suspend () -> T): Result<T> = try {
        Result.success(container.guarded(block))
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        Result.failure(e)
    }

    private class PreparedAudio(val file: File, val container: AudioContainer)

    companion object {
        private const val LIMIT = 200L
        private const val SECRETARY_EVENT = "secretary://event"
        private const val TTS_EVENT = "tts_audio"
        private const val TICK_MS = 250L
        private const val PURGE_AGE_MS = 60L * 60L * 1000L

        fun factory(container: AppContainer, context: Context): ViewModelProvider.Factory = viewModelFactory {
            initializer { AssistantViewModel(container, context) }
        }
    }
}
