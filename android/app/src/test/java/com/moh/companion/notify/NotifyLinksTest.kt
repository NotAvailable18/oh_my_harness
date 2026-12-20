package com.moh.companion.notify

import com.moh.companion.ui.nav.DeepLink
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NotifyLinksTest {

    private fun roundTrip(link: DeepLink?): DeepLink? = NotifyLinks.decode(NotifyLinks.encode(link))

    @Test
    fun sessionRoundTripsWithAndWithoutWorkspace() {
        assertEquals(DeepLink.Session("s1", "proj"), roundTrip(DeepLink.Session("s1", "proj")))
        assertEquals(DeepLink.Session("s1", null), roundTrip(DeepLink.Session("s1", null)))
    }

    @Test
    fun taskRoundTrips() {
        assertEquals(DeepLink.Task(42L), roundTrip(DeepLink.Task(42L)))
    }

    @Test
    fun questionRoundTripsWithPartialIds() {
        assertEquals(DeepLink.Question("s1", "q1"), roundTrip(DeepLink.Question("s1", "q1")))
        assertEquals(DeepLink.Question("s1", null), roundTrip(DeepLink.Question("s1", null)))
        assertEquals(DeepLink.Question(null, "q1"), roundTrip(DeepLink.Question(null, "q1")))
        assertEquals(DeepLink.Question(null, null), roundTrip(DeepLink.Question(null, null)))
    }

    @Test
    fun assistantRoundTrips() {
        assertEquals(DeepLink.Assistant, roundTrip(DeepLink.Assistant))
    }

    @Test
    fun nullLinkLeavesNoExtras() {
        assertTrue(NotifyLinks.encode(null).isEmpty())
        assertNull(NotifyLinks.decode(emptyMap()))
    }

    @Test
    fun brokenOrIncompleteExtrasAreDropped() {
        assertNull(NotifyLinks.decode(mapOf(NotifyLinks.EXTRA_LINK to "task", NotifyLinks.EXTRA_TASK_ID to "abc")))
        assertNull(NotifyLinks.decode(mapOf(NotifyLinks.EXTRA_LINK to "session")))
        assertNull(NotifyLinks.decode(mapOf(NotifyLinks.EXTRA_LINK to "unknown")))
    }
}
