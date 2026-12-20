package com.moh.companion.ui.projects

import com.moh.companion.net.dto.ArchivedWorkspace
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ProjectLogicTest {

    @Test
    fun pathValidationAcceptsAbsolutePcPaths() {
        assertNull(validateProjectPath("D:\\AI\\my-project"))
        assertNull(validateProjectPath("d:/work/x"))
        assertNull(validateProjectPath("\\\\server\\share\\x"))
        assertNull(validateProjectPath("/srv/x"))
    }

    @Test
    fun pathValidationRejectsBlankAndRelativePaths() {
        assertEquals("Укажите путь к папке проекта", validateProjectPath("   "))
        assertEquals(false, isAbsolutePcPath("my-project"))
        assertEquals(false, isAbsolutePcPath("D:"))
    }

    @Test
    fun archivesAreSortedNewestFirst() {
        val older = ArchivedWorkspace(id = "a", archivedAt = "2026-01-01T10:00:00+00:00")
        val newer = ArchivedWorkspace(id = "b", archivedAt = "2026-03-01T10:00:00+00:00")
        assertEquals(listOf("b", "a"), sortArchives(listOf(older, newer)).map { it.id })
    }

    @Test
    fun cleanNameDropsBlankInput() {
        assertNull(cleanProjectName("   "))
        assertEquals("Имя", cleanProjectName("  Имя "))
    }
}
