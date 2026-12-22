package com.moh.companion.net.dto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

// Зеркало Rust-структур моста (src/*.rs, src-tauri/src/main.rs). Имена snake_case — через @SerialName.
// Все поля, кроме идентификаторов, имеют значения по умолчанию: неизвестные поля ПК игнорируются.

@Serializable
data class Workspace(
    val id: String,
    val name: String = "",
    val path: String = "",
    val icon: String? = null,
    @SerialName("added_at") val addedAt: String = "",
)

@Serializable
data class ArchivedWorkspace(
    val id: String,
    val name: String = "",
    val path: String = "",
    @SerialName("archive_dir") val archiveDir: String = "",
    @SerialName("archived_at") val archivedAt: String = "",
    val sessions: Long = 0,
)

@Serializable
data class SessionMeta(
    val id: String,
    val path: String = "",
    val title: String = "",
    val messages: Long = 0,
    @SerialName("est_tokens") val estTokens: Long = 0,
    @SerialName("updated_at") val updatedAt: String = "",
    val profile: String? = null,
    val provider: String? = null,
    val model: String? = null,
    /** Галка «командная работа» сессии: субагенты разрешены (set_session_subagents). */
    val subagents: Boolean = false,
)

@Serializable
data class Profile(
    val id: String,
    val name: String = "",
    val description: String = "",
    val prompt: String? = null,
    val tools: List<String> = emptyList(),
    val mcp: List<String> = emptyList(),
    val builtin: Boolean = false,
)

@Serializable
data class ModelInfo(
    val id: String,
    val display: String? = null,
    val context: Long? = null,
    @SerialName("max_output") val maxOutput: Long? = null,
    val images: Boolean? = null,
    val audio: Boolean? = null,
    @SerialName("reasoning_enabled") val reasoningEnabled: Boolean = true,
    val missing: Boolean = false,
)

@Serializable
data class Provider(
    val id: String,
    val name: String = "",
    @SerialName("base_url") val baseUrl: String = "",
    @SerialName("api_key") val apiKey: String? = null,
    @SerialName("api_key_env") val apiKeyEnv: String? = null,
    val models: List<ModelInfo> = emptyList(),
    @SerialName("selected_model") val selectedModel: String? = null,
    @SerialName("send_images") val sendImages: Boolean? = null,
    val protocol: String = "openai",
    val kind: String? = null,
)

@Serializable
data class SttSettings(
    val enabled: Boolean = false,
    @SerialName("base_url") val baseUrl: String = "",
    @SerialName("timeout_s") val timeoutS: Long = 60,
    val mode: String = "insert",
    val language: String = "ru",
    @SerialName("text_mode") val textMode: String = "e2e",
    @SerialName("auto_send") val autoSend: Boolean = false,
)

@Serializable
data class UiPrefs(
    val veil: Float = 0.24f,
    val panel: Float = 0.28f,
    val bg: String = "#2a2a2e",
)

/** Настройки GUI (`get_settings`). Для сохранения передавайте сырой JsonObject, см. SettingsRepository. */
@Serializable
data class GuiSettings(
    val providers: List<Provider> = emptyList(),
    @SerialName("active_provider") val activeProvider: String = "",
    @SerialName("selected_model") val selectedModel: String? = null,
    @SerialName("context_budget_tokens") val contextBudgetTokens: Long = 0,
    @SerialName("auto_compact") val autoCompact: Boolean = true,
    @SerialName("compact_trigger_percent") val compactTriggerPercent: Long = 80,
    @SerialName("max_tool_rounds") val maxToolRounds: Long = 0,
    @SerialName("loop_repeats") val loopRepeats: Long = 3,
    @SerialName("show_reasoning") val showReasoning: Boolean = true,
    val pretty: Boolean = false,
    @SerialName("reasoning_mode") val reasoningMode: String? = null,
    /** Язык ответов: null — на языке обращения, "program" — на языке программы (русский). */
    val language: String? = null,
    val fake: Boolean = false,
    val stt: SttSettings = SttSettings(),
    val ui: UiPrefs = UiPrefs(),
    @SerialName("profile_id") val profileId: String = "codex",
)

/** Конфиг приложения (data/config.json), только чтение: `app_cfg_get`. */
@Serializable
data class AppCfg(
    @SerialName("max_concurrent_tasks") val maxConcurrentTasks: Long = 1,
    @SerialName("tts_enabled") val ttsEnabled: Boolean = true,
    @SerialName("tts_muted") val ttsMuted: Boolean = false,
    @SerialName("stt_auto_stop_ms") val sttAutoStopMs: Long = 0,
    @SerialName("secretary_stt_mode") val secretarySttMode: String = "auto",
    @SerialName("secretary_auto_send_voice") val secretaryAutoSendVoice: Boolean = false,
    @SerialName("secretary_model") val secretaryModel: String? = null,
    @SerialName("tts_base_url") val ttsBaseUrl: String = "",
    @SerialName("tts_model") val ttsModel: String? = null,
    @SerialName("tts_voice") val ttsVoice: String? = null,
    @SerialName("secretary_tools") val secretaryTools: List<String>? = null,
    @SerialName("auto_run_tasks") val autoRunTasks: Boolean = false,
    @SerialName("float_enabled") val floatEnabled: Boolean = true,
)

/** Строка таймлайна из `load_session`: kind = user | answer | reasoning | tool | notice | round | turn | compact | question. */
@Serializable
data class Block(
    val kind: String = "",
    val id: Long? = null,
    val text: String? = null,
    val meta: JsonObject? = null,
)

/** Вопрос агента (ask_user) из `moh://event` type=question и `pending_asks`. */
@Serializable
data class QuestionItem(
    val id: String = "",
    val question: String = "",
    val options: List<String> = emptyList(),
    val multi: Boolean = false,
)

/** Метрики хода (`metrics::TurnStats`). Дробные значения nullable: serde_json пишет NaN как null. */
@Serializable
data class TurnStats(
    val rounds: Long = 0,
    @SerialName("reasoning_ms") val reasoningMs: Long = 0,
    @SerialName("answer_ms") val answerMs: Long = 0,
    @SerialName("tools_ms") val toolsMs: Long = 0,
    @SerialName("ttft_ms") val ttftMs: Long = 0,
    @SerialName("total_ms") val totalMs: Long = 0,
    @SerialName("prompt_tokens") val promptTokens: Long = 0,
    @SerialName("completion_tokens") val completionTokens: Long = 0,
    @SerialName("reasoning_tokens") val reasoningTokens: Long = 0,
    @SerialName("cached_tokens") val cachedTokens: Long = 0,
    @SerialName("tool_calls") val toolCalls: Long = 0,
    @SerialName("tool_errors") val toolErrors: Long = 0,
    @SerialName("provider_tok_per_sec") val providerTokPerSec: Double? = null,
    @SerialName("provider_prompt_tok_per_sec") val providerPromptTokPerSec: Double? = null,
    val finish: String = "",
    @SerialName("context_tokens") val contextTokens: Long = 0,
    val compacted: Boolean = false,
    val capped: Boolean = false,
    val looped: Boolean = false,
    @SerialName("turn_id") val turnId: Long = 0,
    val partial: Boolean = false,
    @SerialName("skills_loaded") val skillsLoaded: Long = 0,
    @SerialName("skills_tokens") val skillsTokens: Long = 0,
)

/** Сводка сессии для нижней панели (`session_stats`). Ключи camelCase — как отдаёт session_summary. */
@Serializable
data class SessionMetrics(
    val turns: Long = 0,
    val steps: Long = 0,
    val promptTokens: Long = 0,
    val completionTokens: Long = 0,
    val cachedTokens: Long = 0,
    val llmMs: Long = 0,
    val toolsMs: Long = 0,
    val contextBudget: Long = 0,
    val budgetSource: String? = null,
    val hasStats: Boolean = false,
    val estimated: Boolean = false,
    val contextTokens: Long = 0,
    val lastTurn: TurnStats? = null,
    val model: String? = null,
)

/** Разбивка контекста (`context_report`). */
@Serializable
data class ContextReport(
    val system: Long = 0,
    val tools: Long = 0,
    val messages: Long = 0,
    @SerialName("history_total") val historyTotal: Long = 0,
    val summary: Long = 0,
    val covered: Long = 0,
    val count: Long = 0,
    val compacted: Boolean = false,
    val budget: Long = 0,
    val budgetSource: String? = null,
    val model: String = "",
    @SerialName("messages_total") val messagesTotal: Long = 0,
)

/** Результат `compact_now`. */
@Serializable
data class CompactResult(
    val covered: Long = 0,
    val count: Long = 0,
    val summaryTokens: Long = 0,
)
