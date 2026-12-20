package com.moh.companion.net.dto

import com.moh.companion.net.MohEnvelope
import com.moh.companion.net.MohJson
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Фикстуры повторяют форму JSON, которую отдают Rust-структуры моста. */
class DtoParseTest {

    private val json = MohJson.instance

    @Test
    fun parsesHealth() {
        val health = json.decodeFromString(
            HealthResponse.serializer(),
            """{"ok":true,"app":"moh","name":"DESKTOP-7","version":"0.9.0","pairing":true}""",
        )
        assertTrue(health.ok)
        assertEquals("moh", health.app)
        assertEquals("DESKTOP-7", health.name)
        assertTrue(health.pairing)
    }

    @Test
    fun parsesOldHealthWithOnlyOk() {
        val health = json.decodeFromString(HealthResponse.serializer(), """{"ok":true}""")
        assertTrue(health.ok)
        assertEquals("", health.name)
        assertNull(health.version)
    }

    @Test
    fun parsesPairCompleteResponseAndRequest() {
        val response = json.decodeFromString(
            PairCompleteResponse.serializer(),
            """{"device_id":"6f3c2a1e-1111-4222-8333-944455556666","token":"AbC_123-token"}""",
        )
        assertEquals("6f3c2a1e-1111-4222-8333-944455556666", response.deviceId)
        assertEquals("AbC_123-token", response.token)

        val request = json.encodeToString(
            PairCompleteRequest.serializer(),
            PairCompleteRequest(code = "123456", deviceId = "d1", deviceName = "Pixel 8"),
        )
        assertTrue(request.contains("\"device_id\":\"d1\""))
        assertTrue(request.contains("\"device_name\":\"Pixel 8\""))
    }

    @Test
    fun ignoresUnknownFieldsEverywhere() {
        val health = json.decodeFromString(
            HealthResponse.serializer(),
            """{"ok":true,"app":"moh","name":"x","future":{"a":[1,2]}}""",
        )
        assertEquals("x", health.name)
    }

    @Test
    fun parsesTask() {
        val task = json.decodeFromString(
            Task.serializer(),
            """
            {"id":42,"title":"Собрать релиз","description":null,"prompt":"Проверить сборку",
             "workspace_path":"D:/proj/moh","task_type_id":3,"model_id":null,"status":"doing",
             "priority":"high","session_id":"sess_9","queued_at":null,"queue_position":null,
             "pinned":false,"pinned_at":null,"current_stage":"build","plan_progress":"2/5",
             "created_at":"2026-12-18T10:00:00+00:00","updated_at":"2026-12-18T10:05:00+00:00",
             "started_at":"2026-12-18T10:01:00+00:00","finished_at":null,"task_type_name":"Сборка"}
            """.trimIndent(),
        )
        assertEquals(42L, task.id)
        assertEquals(TaskStatus.DOING, task.status)
        assertNull(task.description)
        assertEquals("2/5", task.planProgress)
        assertEquals("Сборка", task.taskTypeName)
        assertEquals(3L, task.taskTypeId)
    }

    @Test
    fun parsesTurnDeltaEnvelopeAndEvent() {
        val envelope = json.decodeFromString(
            MohEnvelope.serializer(),
            """{"seq":12,"ts":1700000000000,"name":"moh://event","payload":{"type":"delta","text":"Привет","sid":"s1"}}""",
        )
        assertEquals(12L, envelope.seq)
        assertEquals("moh://event", envelope.name)
        assertEquals(MohEvent.Delta(text = "Привет", sid = "s1"), MohEvent.parse(envelope.payload, json))
    }

    @Test
    fun parsesQuestionEvent() {
        val payload = json.parseToJsonElement(
            """{"type":"question","id":"call_7","items":[{"id":"q1","question":"Как поступить?","options":["A","B"],"multi":false}],"sid":"s1"}""",
        )
        val event = MohEvent.parse(payload, json) as MohEvent.Question
        assertEquals("call_7", event.id)
        assertEquals("s1", event.sid)
        val item = event.items.single()
        assertEquals("q1", item.id)
        assertEquals("Как поступить?", item.question)
        assertEquals(listOf("A", "B"), item.options)
        assertEquals(false, item.multi)
    }

    @Test
    fun parsesTurnEndWithNullTokenRate() {
        val payload = json.parseToJsonElement(
            """{"type":"turn_end","sid":"s1","stats":{"rounds":2,"total_ms":1500,"prompt_tokens":123,
               "completion_tokens":45,"reasoning_tokens":5,"tool_calls":1,"provider_tok_per_sec":null,
               "finish":"stop","turn_id":7,"partial":false,"skills_loaded":0,"skills_tokens":0}}""",
        )
        val event = MohEvent.parse(payload, json) as MohEvent.TurnEnd
        assertEquals(123L, event.stats.promptTokens)
        assertEquals(7L, event.stats.turnId)
        assertNull(event.stats.providerTokPerSec)
        assertEquals("stop", event.stats.finish)
    }

    @Test
    fun parsesDoneWithErrorAndUnknownType() {
        val done = MohEvent.parse(json.parseToJsonElement("""{"type":"done","error":"boom","sid":"s1"}"""), json)
        assertEquals(MohEvent.Done(error = "boom", sid = "s1"), done)

        val unknown = MohEvent.parse(json.parseToJsonElement("""{"type":"brand_new","sid":"s2"}"""), json)
        assertEquals("brand_new", (unknown as MohEvent.Unknown).type)
        assertEquals("s2", unknown.sid)
    }

    @Test
    fun parsesEnvelopeWithoutSeqAndTs() {
        val envelope = json.decodeFromString(
            MohEnvelope.serializer(),
            """{"name":"moh://lagged","payload":{"missed":3}}""",
        )
        assertEquals(0L, envelope.seq)
        assertEquals(0L, envelope.ts)
    }

    @Test
    fun parsesWorkspaceAndSessionMeta() {
        val workspace = json.decodeFromString(
            Workspace.serializer(),
            """{"id":"w1","name":"Moh","path":"D:/AI/moh","icon":"⧉","added_at":"2026-12-01T00:00:00Z"}""",
        )
        assertEquals("⧉", workspace.icon)
        val session = json.decodeFromString(
            SessionMeta.serializer(),
            """{"id":"s1","path":"p","title":"Чат","messages":4,"est_tokens":900,"updated_at":"2026-12-18T10:00:00Z","profile":"codex","provider":null,"model":null}""",
        )
        assertEquals(4L, session.messages)
        assertEquals("codex", session.profile)
        assertNull(session.model)
    }
}
