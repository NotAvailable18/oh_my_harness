package com.moh.companion.ui.settings

import com.moh.companion.net.MohJson
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsJsonTest {

    private fun obj(text: String): JsonObject = MohJson.instance.parseToJsonElement(text).jsonObject

    private val base = obj(
        """
        {
          "providers": [
            {"id":"local","name":"Локальный","base_url":"http://127.0.0.1:8080/v1","api_key":"local",
             "api_key_env":null,"models":[{"id":"m1","display":"Модель 1","context":32000,
             "reasoning_levels":[{"level":"low","api_value":"low"}]}],"selected_model":"m1",
             "send_images":null,"protocol":"openai","kind":null,"extra_provider_field":42}
          ],
          "active_provider":"local",
          "selected_model":"m1",
          "context_budget_tokens":16000,
          "compact_trigger_percent":80,
          "stt":{"enabled":false,"base_url":"http://stt","timeout_s":60,"mode":"insert",
                 "language":"ru","text_mode":"e2e","auto_send":false,"stt_unknown":"keep"},
          "web":{"timeout_s":15,"engines":["ddg"]},
          "genui":{"cards":true},
          "http2":false,
          "profile_id":"codex"
        }
        """.trimIndent(),
    )

    @Test
    fun withValuePreservesUnknownFieldsAndOrder() {
        val out = base.withValue("context_budget_tokens", JsonPrimitive(24000))
        assertEquals("24000", out["context_budget_tokens"]!!.jsonPrimitive.content)
        assertEquals(base["web"], out["web"])
        assertEquals(base["genui"], out["genui"])
        assertEquals(base["http2"], out["http2"])
        assertEquals(base.keys.toList(), out.keys.toList())
    }

    @Test
    fun setSttValueKeepsUnknownSttFields() {
        val out = base.setSttValue("enabled", JsonPrimitive(true))
        val stt = out["stt"] as JsonObject
        assertEquals("true", stt["enabled"]!!.jsonPrimitive.content)
        assertEquals("keep", stt["stt_unknown"]!!.jsonPrimitive.content)
        assertEquals("http://stt", stt["base_url"]!!.jsonPrimitive.content)
    }

    @Test
    fun upsertNewProviderAppendsCustomEntry() {
        val form = ProviderForm(
            id = "acme",
            name = "Acme",
            baseUrl = "https://acme.example/v1",
            apiKey = "  sk-1  ",
            isNew = true,
        )
        val out = base.upsertProvider(form)
        val providers = out.providerObjects()
        assertEquals(2, providers.size)
        val acme = providers.last()
        assertEquals("acme", acme.str("id"))
        assertEquals("custom", acme.str("kind"))
        assertEquals("sk-1", acme.str("api_key"))
        assertNull(acme.str("api_key_env"))
        assertEquals("local", out.str("active_provider"))
    }

    @Test
    fun upsertExistingProviderKeepsFieldsOutsideTheForm() {
        val form = providerFormOf(base.providerObjects().first()).copy(name = "Renamed", selectedModel = "m1")
        val out = base.upsertProvider(form)
        val p = out.providerObjects().first()
        assertEquals("Renamed", p.str("name"))
        assertEquals("42", p["extra_provider_field"]!!.jsonPrimitive.content)
        val model = p.arrOf("models").first() as JsonObject
        assertEquals("low", (model["reasoning_levels"] as JsonArray).first().jsonObject.str("level"))
    }

    @Test
    fun upsertSetsActiveWhenNoneSelected() {
        val noActive = base.withValue("active_provider", JsonPrimitive(""))
        val out = noActive.upsertProvider(ProviderForm(id = "fresh", name = "Fresh", baseUrl = "http://x", isNew = true))
        assertEquals("fresh", out.str("active_provider"))
    }

    @Test
    fun removeActiveProviderPicksFirstRemainingAndDropsOrphanDefaultModel() {
        val withSecond = base.upsertProvider(ProviderForm(id = "second", name = "Second", baseUrl = "http://y", isNew = true))
            .withValue("active_provider", JsonPrimitive("local"))
        val out = withSecond.removeProvider("local")
        assertEquals("second", out.str("active_provider"))
        assertEquals(1, out.providerObjects().size)
        assertTrue(out["selected_model"] is JsonNull)
    }

    @Test
    fun removeInactiveProviderKeepsActive() {
        val withSecond = base.upsertProvider(ProviderForm(id = "second", name = "Second", baseUrl = "http://y", isNew = true))
        val out = withSecond.removeProvider("second")
        assertEquals("local", out.str("active_provider"))
        assertEquals("m1", out.str("selected_model"))
    }

    @Test
    fun mirrorFetchedModelsReplacesModelsAndFixesSelection() {
        val fetched = JsonArray(
            listOf(
                obj("""{"id":"new-a","display":"A","missing":false}"""),
                obj("""{"id":"new-b","missing":true}"""),
            ),
        )
        val out = base.mirrorFetchedModels("local", fetched)
        val p = out.providerObjects().first()
        assertEquals(2, p.arrOf("models").size)
        assertEquals("new-a", p.str("selected_model"))
        // Общая модель не трогается: сервер её не меняет
        assertEquals("m1", out.str("selected_model"))
    }

    @Test
    fun mirrorKeepsCurrentSelectionWhenStillPresent() {
        val fetched = JsonArray(listOf(obj("""{"id":"m1"}"""), obj("""{"id":"m2"}""")))
        val out = base.mirrorFetchedModels("local", fetched)
        assertEquals("m1", out.providerObjects().first().str("selected_model"))
    }

    @Test
    fun normalizeClampsValuesAndFillsLanguage() {
        val raw = base
            .withValue("compact_trigger_percent", JsonPrimitive(150))
            .withValue("max_tool_rounds", JsonPrimitive(0))
            .setSttValue("language", JsonPrimitive("   "))
            .setSttValue("timeout_s", JsonPrimitive(0))
        val out = normalizeForSave(raw)
        assertEquals("95", out["compact_trigger_percent"]!!.jsonPrimitive.content)
        assertEquals("1", out["max_tool_rounds"]!!.jsonPrimitive.content)
        val stt = out["stt"] as JsonObject
        assertEquals("ru", stt.str("language"))
        assertEquals("1", stt["timeout_s"]!!.jsonPrimitive.content)
        assertEquals(base["web"], out["web"])
    }

    @Test
    fun normalizeKeepsLowerCompactBoundInRange() {
        val out = normalizeForSave(base.withValue("compact_trigger_percent", JsonPrimitive(2)))
        assertEquals("5", out["compact_trigger_percent"]!!.jsonPrimitive.content)
    }

    @Test
    fun manualModelHasServerDefaults() {
        val model = manualModelJson("custom-model")
        assertEquals("custom-model", model.str("id"))
        assertNull(model.str("context"))
        assertTrue(model["reasoning_enabled"]!!.jsonPrimitive.content == "true")
        assertEquals(4, model.arrOf("reasoning_levels").size)
        assertFalse(model.arrOf("reasoning_levels").isEmpty())
    }
}
