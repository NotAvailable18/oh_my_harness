package com.moh.companion.ui.notes

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NotesLogicTest {

    @Test
    fun snippetCollapsesWhitespaceAndTruncatesWithEllipsis() {
        assertEquals("a b c", NotesLogic.snippet("a \n  b\t c "))
        assertEquals("x".repeat(90) + "…", NotesLogic.snippet("x".repeat(100)))
        assertEquals("abc", NotesLogic.snippet("abc", limit = 3))
        assertEquals("ab…", NotesLogic.snippet("abcd", limit = 2))
    }

    @Test
    fun normalizeTagStripsHashAndSpaces() {
        assertEquals("идеи", NotesLogic.normalizeTag("  #идеи "))
        assertEquals("", NotesLogic.normalizeTag("#  "))
    }

    @Test
    fun addTagsSkipsBlankAndCaseInsensitiveDuplicates() {
        val tags = NotesLogic.addTags(listOf("Работа"), listOf("работа", " ", "#идеи", "идеи", "дом"))
        assertEquals(listOf("Работа", "идеи", "дом"), tags)
    }

    @Test
    fun commaCompletesTagsAndKeepsTheRemainder() {
        val (tags, rest) = NotesLogic.consumeTagInput(listOf("a"), "b, c, d")
        assertEquals(listOf("a", "b", "c"), tags)
        assertEquals(" d", rest)
    }

    @Test
    fun inputWithoutCommaStaysInTheField() {
        val (tags, rest) = NotesLogic.consumeTagInput(emptyList(), "тег")
        assertEquals(emptyList<String>(), tags)
        assertEquals("тег", rest)
    }

    @Test
    fun removeTagAndSaveRules() {
        assertEquals(listOf("b"), NotesLogic.removeTag(listOf("a", "b"), "a"))
        assertFalse(NotesLogic.canSave("  ", "\n"))
        assertTrue(NotesLogic.canSave("", "текст"))
        assertTrue(NotesLogic.canSave("заголовок", ""))
    }

    @Test
    fun editorIsDirtyOnFieldOrPendingTagChange() {
        val base = NoteFields("t", "c", listOf("x"))
        assertFalse(NoteEditor(noteId = "1", fields = base, baseline = base).dirty)
        assertTrue(NoteEditor(noteId = "1", fields = base.copy(title = "t2"), baseline = base).dirty)
        assertTrue(NoteEditor(noteId = "1", fields = base, baseline = base, tagInput = "новый").dirty)
    }
}
