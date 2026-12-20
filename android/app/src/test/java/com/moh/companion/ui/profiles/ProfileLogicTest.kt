package com.moh.companion.ui.profiles

import com.moh.companion.net.dto.Profile
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ProfileLogicTest {

    @Test
    fun profileIdRulesMatchPc() {
        assertTrue(isValidProfileId("codex"))
        assertTrue(isValidProfileId("my-prof_2"))
        assertFalse(isValidProfileId("a"))
        assertFalse(isValidProfileId("Codex"))
        assertFalse(isValidProfileId("1abc"))
        assertFalse(isValidProfileId("has space"))
    }

    @Test
    fun generatedIdIsAlwaysValid() {
        assertEquals("u0", newProfileId(0L))
        assertTrue(isValidProfileId(newProfileId(1_750_000_000_000L)))
        assertTrue(isValidProfileId(newProfileId(System.currentTimeMillis())))
    }

    @Test
    fun nameListSplitsOnCommaSemicolonAndNewline() {
        assertEquals(listOf("a", "b", "c"), parseNameList("a, b;c\n a ,, b"))
        assertEquals(emptyList<String>(), parseNameList("  ,  \n "))
    }

    @Test
    fun draftBecomesProfileWithNullPromptWhenBlank() {
        val profile = ProfileDraft(name = " Ревью ", description = " d ", prompt = "   ", tools = "read_file, list_dir")
            .toProfile("u1")
        assertEquals("u1", profile.id)
        assertEquals("Ревью", profile.name)
        assertEquals("d", profile.description)
        assertNull(profile.prompt)
        assertEquals(listOf("read_file", "list_dir"), profile.tools)
        assertFalse(profile.builtin)
    }

    @Test
    fun profileRoundTripsThroughDraft() {
        val original = Profile(id = "x-1", name = "N", description = "D", prompt = "P", tools = listOf("a", "b"), mcp = listOf("m"))
        val back = original.toDraft().toProfile(original.id)
        assertEquals(original.copy(builtin = false), back)
    }

    @Test
    fun draftNeedsNameToSave() {
        assertFalse(ProfileDraft(name = "  ").canSave)
        assertTrue(ProfileDraft(name = "x").canSave)
    }

    @Test
    fun builtinProfilesCannotBeDeleted() {
        assertFalse(canDelete(Profile(id = "codex", name = "Кодер", builtin = true)))
        assertTrue(canDelete(Profile(id = "mine", name = "Мой")))
    }
}
