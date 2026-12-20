package com.moh.companion.ui.chat

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Base64

class ChatAttachmentsTest {

    @Test
    fun kindFollowsMimeThenExtension() {
        assertEquals("image", AttachmentRules.kindOf("photo.bin", "image/jpeg"))
        assertEquals("audio", AttachmentRules.kindOf("voice", "audio/ogg"))
        assertEquals("text", AttachmentRules.kindOf("notes.md", null))
        assertEquals("image", AttachmentRules.kindOf("PHOTO.JPG", "application/octet-stream"))
        assertEquals("audio", AttachmentRules.kindOf("clip.m4a", ""))
        assertNull(AttachmentRules.kindOf("archive.zip", "application/zip"))
    }

    @Test
    fun imageIsBase64EncodedWithGivenMime() {
        val bytes = byteArrayOf(1, 2, 3, 4)
        val result = AttachmentRules.build("a.png", "image/png", bytes)
        val attachment = (result as AttachmentResult.Ok).attachment
        assertEquals("image", attachment.kind)
        assertEquals("image/png", attachment.mime)
        assertEquals(4L, attachment.size)
        assertEquals(Base64.getEncoder().encodeToString(bytes), attachment.data)
        assertNull(attachment.text)
    }

    @Test
    fun textFileKeepsContentAndFallsBackToPlainMime() {
        val bytes = "привет, мир".toByteArray(Charsets.UTF_8)
        val result = AttachmentRules.build("note.txt", "application/octet-stream", bytes)
        val attachment = (result as AttachmentResult.Ok).attachment
        assertEquals("text", attachment.kind)
        assertEquals("text/plain", attachment.mime)
        assertEquals("привет, мир", attachment.text)
        assertNull(attachment.data)
    }

    @Test
    fun unknownTypeIsAcceptedOnlyWhenItIsText() {
        val text = AttachmentRules.build("data", null, "строка".toByteArray(Charsets.UTF_8))
        assertEquals("text", (text as AttachmentResult.Ok).attachment.kind)

        val binary = AttachmentRules.build("data.bin", null, byteArrayOf(0, 1, 2))
        assertTrue(binary is AttachmentResult.Failed)
    }

    @Test
    fun emptyFileIsRejected() {
        val result = AttachmentRules.build("a.png", "image/png", ByteArray(0))
        assertEquals("«a.png» пустой.", (result as AttachmentResult.Failed).message)
    }

    @Test
    fun oversizedImageIsRejectedWithLimitInMessage() {
        val tooBig = ByteArray(AttachmentRules.MAX_IMAGE_BYTES + 1)
        val result = AttachmentRules.build("big.jpg", "image/jpeg", tooBig)
        assertEquals("«big.jpg» больше 8 МБ.", (result as AttachmentResult.Failed).message)
    }

    @Test
    fun exactLimitIsAccepted() {
        val atLimit = ByteArray(AttachmentRules.MAX_AUDIO_BYTES) { 1 }
        val result = AttachmentRules.build("voice.wav", "audio/wav", atLimit)
        assertEquals("audio", (result as AttachmentResult.Ok).attachment.kind)
    }

    @Test
    fun invalidUtf8IsNotText() {
        assertNull(AttachmentRules.decodeUtf8(byteArrayOf(0xC3.toByte(), 0x28)))
        assertEquals("ok", AttachmentRules.decodeUtf8("ok".toByteArray(Charsets.UTF_8)))
    }
}
