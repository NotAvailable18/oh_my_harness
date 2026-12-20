package com.moh.companion.notify

import com.moh.companion.net.MohEnvelope
import com.moh.companion.net.MohJson
import com.moh.companion.ui.nav.DeepLink
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NotifyDraftTest {

    private fun notifyFrame(payload: String) = MohEnvelope(
        seq = 1,
        ts = 1,
        name = NotifyMapper.NOTIFY,
        payload = MohJson.instance.parseToJsonElement(payload),
    )

    private fun eventFrame(payload: String) = MohEnvelope(
        seq = 2,
        ts = 2,
        name = NotifyMapper.EVENT,
        payload = MohJson.instance.parseToJsonElement(payload),
    )

    @Test
    fun turnDoneTakesSessionFromLastEventBecauseNotifyHasNoSid() {
        val draft = NotifyDrafts.from(
            notifyFrame("""{"event":"turn_done","kind":"answer","title":"Ответ готов","body":"Готово"}"""),
            lastSid = "s1",
        )!!
        assertEquals(NotifyCategory.TURN_DONE, draft.category)
        assertEquals(DeepLink.Session("s1", null), draft.target)
        assertEquals("Готово", draft.body)
        assertTrue(draft.immediate)
    }

    @Test
    fun turnDoneWithoutAnySessionHasNoTarget() {
        val draft = NotifyDrafts.from(notifyFrame("""{"event":"turn_done","title":"t","body":"b"}"""), lastSid = null)!!
        assertNull(draft.target)
    }

    @Test
    fun explicitSidAndWorkspaceWinOverLastSid() {
        val draft = NotifyDrafts.from(
            notifyFrame("""{"event":"turn_done","title":"t","body":"b","sid":"s7","ws":"proj"}"""),
            lastSid = "s1",
        )!!
        assertEquals(DeepLink.Session("s7", "proj"), draft.target)
    }

    @Test
    fun turnErrorFromNotifyAndFromDoneShareOneDedupKey() {
        val fromDone = NotifyDrafts.from(eventFrame("""{"type":"done","sid":"s1","error":"boom"}"""), lastSid = null)!!
        val fromNotify = NotifyDrafts.from(
            notifyFrame("""{"event":"turn_error","kind":"error","title":"Ошибка хода","body":"boom"}"""),
            lastSid = "s1",
        )!!
        assertEquals(fromDone.dedupKey, fromNotify.dedupKey)
        assertEquals(NotifyCategory.TURN_ERROR, fromDone.category)
        assertEquals(DeepLink.Session("s1", null), fromDone.target)
        assertEquals("boom", fromDone.body)
        // производное от done ждёт notify, notify публикуется сразу
        assertFalse(fromDone.immediate)
        assertTrue(fromNotify.immediate)
        assertEquals("Ошибка хода", fromNotify.title)
    }

    @Test
    fun doneWithoutErrorYieldsNothing() {
        assertNull(NotifyDrafts.from(eventFrame("""{"type":"done","sid":"s1"}"""), lastSid = null))
    }

    @Test
    fun questionKeepsSessionAndFirstQuestionId() {
        val draft = NotifyDrafts.from(
            notifyFrame(
                """{"event":"question","kind":"question","title":"Агент ждёт ответа","body":"Какой файл?",""" +
                    """"sid":"s9","ws":"proj","ask":[{"id":"q1","question":"Какой файл?"},{"id":"q2"}]}""",
            ),
            lastSid = null,
        )!!
        assertEquals(NotifyCategory.QUESTION, draft.category)
        assertEquals(DeepLink.Question("s9", "q1"), draft.target)
    }

    @Test
    fun differentQuestionsGetDifferentDedupKeys() {
        val first = NotifyDrafts.from(
            notifyFrame("""{"event":"question","sid":"s1","ask":[{"id":"q1"}]}"""),
            lastSid = null,
        )!!
        val second = NotifyDrafts.from(
            notifyFrame("""{"event":"question","sid":"s1","ask":[{"id":"q2"}]}"""),
            lastSid = null,
        )!!
        assertNotEquals(first.dedupKey, second.dedupKey)
    }

    @Test
    fun secretaryCategoriesOpenAssistant() {
        for (event in listOf("secretary_question", "secretary_done", "secretary_error")) {
            val draft = NotifyDrafts.from(notifyFrame("""{"event":"$event","title":"t","body":"b"}"""), lastSid = "s1")!!
            assertEquals("event=$event", DeepLink.Assistant, draft.target)
        }
    }

    @Test
    fun taskDoneOpensTaskById() {
        val draft = NotifyDrafts.from(
            notifyFrame("""{"event":"task_done","title":"Задача выполнена","body":"x","task_id":42}"""),
            lastSid = null,
        )!!
        assertEquals(DeepLink.Task(42L), draft.target)
    }

    @Test
    fun taskErrorFallsBackToSessionWithoutTaskId() {
        val draft = NotifyDrafts.from(
            notifyFrame("""{"event":"task_error","title":"t","body":"b","sid":"s3"}"""),
            lastSid = null,
        )!!
        assertEquals(DeepLink.Session("s3", null), draft.target)
    }

    @Test
    fun taskErrorWithoutAnyIdHasNoTarget() {
        val draft = NotifyDrafts.from(notifyFrame("""{"event":"task_error","title":"t","body":"b"}"""), lastSid = null)!!
        assertNull(draft.target)
    }

    @Test
    fun blankTitleFallsBackToCategoryTitle() {
        val draft = NotifyDrafts.from(notifyFrame("""{"event":"turn_error","title":"  ","body":"b"}"""), lastSid = null)!!
        assertEquals(NotifyCategory.TURN_ERROR.title, draft.title)
    }

    @Test
    fun unknownEventYieldsNothingEvenWithKnownKind() {
        assertNull(NotifyDrafts.from(notifyFrame("""{"event":"queue_updated","kind":"answer"}"""), lastSid = "s1"))
    }
}
