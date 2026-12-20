package com.moh.companion.ui.assistant

import com.moh.companion.net.MohException
import com.moh.companion.net.MohJson
import com.moh.companion.net.dto.AppCfg
import com.moh.companion.net.dto.SttStatus
import com.moh.companion.voice.VoiceFormat
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AssistantLogicTest {

    private fun json(text: String) = MohJson.instance.parseToJsonElement(text)

    @Test
    fun parsesSecretaryFrames() {
        assertEquals(
            SecretaryFrame.Message("mobile", "user", "привет"),
            AssistantFrames.parseSecretary(json("""{"type":"message","scope":"mobile","role":"user","text":"привет"}""")),
        )
        assertEquals(
            SecretaryFrame.Delta("mobile", "ку"),
            AssistantFrames.parseSecretary(json("""{"type":"delta","scope":"mobile","text":"ку"}""")),
        )
        assertEquals(
            SecretaryFrame.Done("mobile", null),
            AssistantFrames.parseSecretary(json("""{"type":"done","scope":"mobile","error":null}""")),
        )
        assertEquals(
            SecretaryFrame.Done("mobile", "сбой"),
            AssistantFrames.parseSecretary(json("""{"type":"done","scope":"mobile","error":"сбой"}""")),
        )
        assertEquals(
            SecretaryFrame.Done("mobile", null),
            AssistantFrames.parseSecretary(json("""{"type":"done","scope":"mobile","error":"  "}""")),
        )
        assertEquals(
            SecretaryFrame.Other("mobile", "round"),
            AssistantFrames.parseSecretary(json("""{"type":"round","scope":"mobile","round":1}""")),
        )
    }

    @Test
    fun rejectsFramesWithoutTypeOrObjectPayload() {
        assertNull(AssistantFrames.parseSecretary(json("""{"scope":"mobile"}""")))
        assertNull(AssistantFrames.parseSecretary(json("\"text\"")))
    }

    @Test
    fun parsesTtsFrames() {
        assertEquals(
            TtsFrame("mobile", "QUJD", null),
            AssistantFrames.parseTts(json("""{"data":"QUJD","scope":"mobile"}""")),
        )
        assertEquals(
            TtsFrame("mobile", null, "нет модели"),
            AssistantFrames.parseTts(json("""{"error":"нет модели","scope":"mobile"}""")),
        )
        assertEquals(
            TtsFrame("desktop", null, null),
            AssistantFrames.parseTts(json("""{"data":"","scope":"desktop"}""")),
        )
    }

    @Test
    fun ttsGateRespectsLocalToggleAndPcConfig() {
        assertFalse(VoiceGate.ttsEnabled(localOn = false, cfg = AppCfg()))
        assertTrue(VoiceGate.ttsEnabled(localOn = true, cfg = null))
        assertTrue(VoiceGate.ttsEnabled(localOn = true, cfg = AppCfg()))
        assertFalse(VoiceGate.ttsEnabled(localOn = true, cfg = AppCfg(ttsEnabled = false)))
        assertFalse(VoiceGate.ttsEnabled(localOn = true, cfg = AppCfg(ttsMuted = true)))
    }

    @Test
    fun attachmentLinesBecomeChips() {
        val body = MessageText.split("Создай задачу\n[вложение: voice-1.wav]\n[вложение: a.png]")
        assertEquals("Создай задачу", body.text)
        assertEquals(listOf("voice-1.wav", "a.png"), body.attachments)
    }

    @Test
    fun plainTextIsTrimmedAtEndAndHasNoChips() {
        val body = MessageText.split("строка 1\nстрока 2  ")
        assertEquals("строка 1\nстрока 2", body.text)
        assertTrue(body.attachments.isEmpty())
    }

    @Test
    fun bracketsWithoutTheMarkerAreText() {
        assertEquals("см. [вложение] текст", MessageText.split("см. [вложение] текст").text)
    }

    @Test
    fun shortRecordingsAreRejected() {
        val quarterSecond = VoiceFormat.BYTES_PER_SECOND / 4
        assertTrue(VoiceInput.isTooShort(quarterSecond - 1))
        assertFalse(VoiceInput.isTooShort(quarterSecond))
    }

    @Test
    fun transcriptIsAppendedToInput() {
        assertEquals("привет мир", VoiceInput.appendTranscript("  привет ", " мир "))
        assertEquals("мир", VoiceInput.appendTranscript("", "мир"))
        assertEquals("", VoiceInput.appendTranscript("  ", "  "))
    }

    @Test
    fun sttAvailabilityFromStatus() {
        assertEquals(
            SttAvailability.Available("whisper · small"),
            SttAvailability.from(SttStatus(ok = true, engine = "whisper", model = "small", loaded = true)),
        )
        assertEquals(
            SttAvailability.Available("whisper · small, модель ещё не загружена"),
            SttAvailability.from(SttStatus(ok = true, engine = "whisper", model = "small", loaded = false)),
        )
        assertEquals(
            SttAvailability.Unavailable("connection refused"),
            SttAvailability.from(SttStatus(ok = false, error = "connection refused")),
        )
        assertEquals(
            SttAvailability.Unavailable("сервер распознавания не отвечает"),
            SttAvailability.from(SttStatus()),
        )
    }

    @Test
    fun serverErrorTextIsShownAsIs() {
        assertEquals("boom", MohException.Server(500, "boom").userMessage())
    }
}
