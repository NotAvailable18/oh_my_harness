package com.moh.companion.ui.settings

import com.moh.companion.net.MohException
import com.moh.companion.net.MohJson
import com.moh.companion.net.dto.GuiSettings
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsModelTest {

    private fun arr(text: String): JsonArray = MohJson.instance.parseToJsonElement(text).jsonArray

    @Test
    fun slugFromLatinName() {
        assertEquals("deepseek-api", slugifyProviderId("DeepSeek API"))
        assertEquals("acme-gateway", slugifyProviderId("  Acme  Gateway!! "))
    }

    @Test
    fun slugFromCyrillicNameIsEmptyOrPrefixed() {
        assertEquals("", slugifyProviderId("Мой провайдер"))
        assertEquals("p-2gis", slugifyProviderId("2GIS"))
    }

    @Test
    fun uniqueIdAddsSuffixOnCollision() {
        assertEquals("provider", uniqueProviderId("", emptySet()))
        assertEquals("deepseek", uniqueProviderId("deepseek", setOf("openai")))
        assertEquals("deepseek-2", uniqueProviderId("deepseek", setOf("deepseek")))
        assertEquals("deepseek-3", uniqueProviderId("deepseek", setOf("deepseek", "deepseek-2")))
    }

    @Test
    fun validationAcceptsGoodForm() {
        val form = ProviderForm(id = "acme", name = "Acme", baseUrl = "https://acme.example/v1", isNew = true)
        assertNull(validateProviderForm(form, setOf("local")))
    }

    @Test
    fun validationRejectsBadId() {
        val form = ProviderForm(id = "Bad Id", name = "X", baseUrl = "http://x", isNew = true)
        assertTrue(validateProviderForm(form, emptySet())!!.startsWith("ID:"))
    }

    @Test
    fun validationRejectsDuplicateNewId() {
        val form = ProviderForm(id = "local", name = "X", baseUrl = "http://x", isNew = true)
        assertEquals("Провайдер «local» уже есть", validateProviderForm(form, setOf("local")))
    }

    @Test
    fun editingExistingProviderAllowsSameId() {
        val form = ProviderForm(id = "local", name = "X", baseUrl = "http://x", isNew = false)
        assertNull(validateProviderForm(form, setOf("local")))
    }

    @Test
    fun validationRejectsBlankNameAndNonHttpUrl() {
        assertEquals(
            "Укажите отображаемое имя",
            validateProviderForm(ProviderForm(id = "a", name = " ", baseUrl = "http://x", isNew = true), emptySet()),
        )
        assertEquals(
            "Адрес должен начинаться с http:// или https://",
            validateProviderForm(ProviderForm(id = "a", name = "A", baseUrl = "ftp://x", isNew = true), emptySet()),
        )
    }

    @Test
    fun modelRowsSkipBrokenEntriesAndReadFlags() {
        val rows = arr(
            """
            [
              {"id":"a","display":"Alpha","context":131072,"images":true,"audio":false,"missing":false},
              {"display":"no id"},
              {"id":"b","context":null,"missing":true}
            ]
            """.trimIndent(),
        ).modelRows()
        assertEquals(2, rows.size)
        assertEquals("Alpha", rows[0].label)
        assertEquals("контекст 131k · картинки", rows[0].meta)
        assertEquals("b", rows[1].label)
        assertEquals("нет на сервере", rows[1].meta)
    }

    @Test
    fun fixSelectionKeepsValidAndFallsBackToLiveModel() {
        val models = arr("""[{"id":"x","missing":true},{"id":"y"}]""")
        assertEquals("y", fixProviderSelection(models, null))
        assertEquals("y", fixProviderSelection(models, "gone"))
        assertEquals("x", fixProviderSelection(models, "x"))
        assertNull(fixProviderSelection(JsonArray(emptyList()), "x"))
    }

    @Test
    fun withoutModelAndWithManualModel() {
        val models = arr("""[{"id":"x"},{"id":"y"}]""")
        assertEquals(listOf("y"), models.withoutModel("x").modelRows().map { it.id })
        val added = models.withManualModel("z")
        assertEquals(listOf("x", "y", "z"), added.modelRows().map { it.id })
        // Повторное добавление не дублирует
        assertEquals(3, added.withManualModel("z").size)
    }

    @Test
    fun contextSizeFormatting() {
        assertEquals("512", formatContextSize(512))
        assertEquals("128k", formatContextSize(128_000))
        assertEquals("1M", formatContextSize(1_000_000))
    }

    @Test
    fun providerFormRoundTripKeepsRawModels() {
        val raw = MohJson.instance.parseToJsonElement(
            """{"id":"p","name":"P","base_url":"http://p","api_key":null,"api_key_env":"P_KEY",
                "models":[{"id":"m","reasoning_levels":[{"level":"off","api_value":"off"}]}],
                "selected_model":"m","send_images":true,"protocol":"anthropic","kind":"custom"}""",
        ).jsonObject
        val form = providerFormOf(raw)
        assertEquals("P_KEY", form.apiKeyEnv)
        assertEquals("anthropic", form.protocol)
        val out = form.copy(name = "Renamed").toJson(raw)
        assertEquals("Renamed", out.str("name"))
        assertEquals(true, out.bool("send_images"))
        assertEquals("custom", out.str("kind"))
        val model = out.arrOf("models").first() as JsonObject
        assertTrue(model.containsKey("reasoning_levels"))
    }

    @Test
    fun effectiveModelPrefersGlobalThenActiveProvider() {
        val json = """
            {"providers":[{"id":"a","name":"A","base_url":"http://a","models":[{"id":"m1"},{"id":"m2"}],"selected_model":"m2"}],
             "active_provider":"a","selected_model":null}
        """.trimIndent()
        val settings: GuiSettings = MohJson.instance.decodeFromString(GuiSettings.serializer(), json)
        assertEquals("m2", effectiveModelId(settings))
        val withGlobal = settings.copy(selectedModel = "m1")
        assertEquals("m1", effectiveModelId(withGlobal))
        assertEquals("m1", modelLabelOf(withGlobal, "m1"))
    }

    @Test
    fun errorTextMapsKnownFailures() {
        assertEquals("Нет связи с ПК. Проверьте сеть и то, что Moh запущен.", settingsErrorText(MohException.Offline()))
        assertEquals("Доступ этого устройства отозван на ПК.", settingsErrorText(MohException.Unauthorized()))
        assertEquals("provider not found: x", settingsErrorText(MohException.Server(400, "provider not found: x")))
        assertEquals("boom", settingsErrorText(IllegalStateException("boom")))
    }

    @Test
    fun presetsMatchDesktopList() {
        assertEquals(7, PROVIDER_PRESETS.size)
        assertEquals("OPENAI_API_KEY", PROVIDER_PRESETS.first { it.id == "openai" }.apiKeyEnv)
    }

    @Test
    fun decodeIgnoresUnknownServerFields() {
        val raw = MohJson.instance.parseToJsonElement(
            """{"providers":[],"active_provider":"","web":{"x":1},"genui":{"cards":true},"http2":false,"future":"v9"}""",
        ).jsonObject
        val typed = decodeSettingsOrNull(raw)
        assertTrue(typed != null)
        assertEquals("", typed!!.activeProvider)
    }
}
