package com.moh.companion.ui.tasks

import com.moh.companion.net.dto.Task
import com.moh.companion.net.dto.TaskStatus
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TaskLogicTest {

    private fun task(
        id: Long,
        status: String = TaskStatus.TODO,
        queue: Long? = null,
        path: String? = null,
        pinned: Boolean = false,
        pinnedAt: String? = null,
        type: String? = null,
    ) = Task(
        id = id,
        title = "t$id",
        status = status,
        queuePosition = queue,
        workspacePath = path,
        pinned = pinned,
        pinnedAt = pinnedAt,
        taskTypeName = type,
    )

    private fun json(text: String): JsonObject = Json.parseToJsonElement(text).jsonObject

    @Test
    fun queueIsSortedByPositionAndSeparatedFromTodo() {
        val tasks = listOf(task(1, queue = 3), task(2, queue = 1), task(3))
        val s = buildSections(tasks, null)
        assertEquals(listOf(2L, 1L), s.queue.map { it.id })
        assertEquals(listOf(3L), s.todo.map { it.id })
        assertEquals(3, s.count(TaskTab.TODO))
    }

    @Test
    fun pinnedTasksComeFirstInTodo() {
        val tasks = listOf(
            task(1),
            task(2, pinned = true, pinnedAt = "2026-01-01T00:00:00Z"),
            task(3),
        )
        assertEquals(listOf(2L, 3L, 1L), buildSections(tasks, null).todo.map { it.id })
    }

    @Test
    fun projectFilterIgnoresSeparatorsTrailingSlashAndCase() {
        val tasks = listOf(task(1, path = "D:\\AI\\Proj"), task(2, path = "d:/ai/other"), task(3))
        val s = buildSections(tasks, "d:/ai/proj/")
        assertEquals(listOf(1L), s.todo.map { it.id })
    }

    @Test
    fun doingAndDoneAreSplitByStatus() {
        val tasks = listOf(task(1, status = TaskStatus.DOING), task(2, status = TaskStatus.DONE), task(3, status = TaskStatus.DONE))
        val s = buildSections(tasks, null)
        assertEquals(1, s.count(TaskTab.DOING))
        assertEquals(2, s.count(TaskTab.DONE))
        assertEquals(listOf(3L, 2L), s.done.map { it.id })
    }

    @Test
    fun globalQueueIgnoresProjectFilter() {
        val tasks = listOf(task(1, queue = 2, path = "D:\\a"), task(2, queue = 1, path = "D:\\b"))
        assertEquals(listOf(2L, 1L), globalQueue(tasks).map { it.id })
    }

    @Test
    fun moveItemMovesForwardAndBackward() {
        val list = listOf(1, 2, 3, 4)
        assertEquals(listOf(2, 3, 1, 4), moveItem(list, 0, 2))
        assertEquals(listOf(4, 1, 2, 3), moveItem(list, 3, 0))
    }

    @Test
    fun moveItemKeepsListForBadIndexes() {
        val list = listOf(1, 2, 3)
        assertEquals(list, moveItem(list, 1, 1))
        assertEquals(list, moveItem(list, -1, 0))
        assertEquals(list, moveItem(list, 0, 3))
    }

    @Test
    fun dropTargetIsRowUnderCenter() {
        val rows = listOf(DragRow(0, 0f, 100f), DragRow(1, 100f, 200f), DragRow(2, 200f, 300f))
        assertEquals(1, dropTargetIndex(150f, rows))
        assertEquals(0, dropTargetIndex(-20f, rows))
        assertEquals(2, dropTargetIndex(350f, rows))
    }

    @Test
    fun dropTargetInGapPicksNearestRow() {
        val rows = listOf(DragRow(0, 0f, 100f), DragRow(2, 150f, 250f))
        assertEquals(0, dropTargetIndex(120f, rows))
        assertEquals(2, dropTargetIndex(140f, rows))
    }

    @Test
    fun dropTargetIsNullWithoutRows() {
        assertNull(dropTargetIndex(10f, emptyList()))
    }

    @Test
    fun draftPatchSendsNullsToClearFields() {
        val patch = TaskDraft(
            title = " Название ",
            description = "   ",
            workspacePath = null,
            taskType = "",
            modelId = "",
            priority = TaskPriority.HIGH,
        ).toPatch()
        assertEquals("Название", patch["title"]?.jsonPrimitive?.content)
        assertEquals(JsonNull, patch["description"])
        assertEquals(JsonNull, patch["workspace_path"])
        assertEquals("", patch["task_type"]?.jsonPrimitive?.content)
        assertEquals(JsonNull, patch["model_id"])
        assertEquals("high", patch["priority"]?.jsonPrimitive?.content)
    }

    @Test
    fun newTaskBodyDropsBlankOptionalFields() {
        val body = TaskDraft(title = "  X  ", description = " ", taskType = "Баг", workspacePath = " ").toNew()
        assertEquals("X", body.title)
        assertNull(body.description)
        assertNull(body.workspacePath)
        assertEquals("Баг", body.taskType)
        assertEquals(TaskPriority.NORMAL, body.priority)
    }

    @Test
    fun draftWithoutTitleCannotBeSaved() {
        assertFalse(TaskDraft(title = "   ").canSave)
        assertTrue(TaskDraft(title = "x").canSave)
    }

    @Test
    fun startMessageReflectsQueueAndAlreadyRunning() {
        assertEquals("Задача запущена", startMessage(json("""{"started":true,"session_id":"s1"}""")))
        assertEquals("Задача уже в работе", startMessage(json("""{"started":true,"already":true}""")))
        assertEquals(
            "Слоты заняты: задача в очереди, позиция 4",
            startMessage(json("""{"queued":true,"position":4}""")),
        )
    }

    @Test
    fun completeMessageMentionsAutoStart() {
        assertEquals("Задача завершена", completeMessage(json("""{"completed":true,"auto_started":null}""")))
        assertEquals(
            "Задача завершена, запущена следующая",
            completeMessage(json("""{"completed":true,"auto_started":{"task_id":7,"session_id":"s"}}""")),
        )
        assertEquals(
            "Задача завершена. Следующая не запущена: нет проекта",
            completeMessage(json("""{"completed":true,"auto_started":{"task_id":7,"error":"нет проекта"}}""")),
        )
    }

    @Test
    fun startNextMessageShowsServerError() {
        assertEquals("нет задач для запуска", startNextMessage(json("""{"queued":false,"error":"нет задач для запуска"}""")))
        assertEquals("Запущена следующая задача", startNextMessage(json("""{"task_id":3,"result":{}}""")))
    }

    @Test
    fun pathBaseNameTakesLastSegment() {
        assertEquals("proj", pathBaseName("D:\\AI\\proj\\"))
        assertEquals("x", pathBaseName("/home/x"))
        assertEquals("proj", pathBaseName("proj"))
    }

    @Test
    fun normalizeProjectPathIsCanonical() {
        assertEquals("d:\\a\\b", normalizeProjectPath(" D:/A/B/ "))
        assertNull(normalizeProjectPath("   "))
        assertNull(normalizeProjectPath(null))
    }

    @Test
    fun priorityLabelsAreRussian() {
        assertEquals("Низкий", TaskPriority.label("low"))
        assertEquals("Обычный", TaskPriority.label(null))
        assertEquals("Высокий", TaskPriority.label("high"))
    }

    @Test
    fun formatTaskDateFallsBackToRawText() {
        assertEquals("—", formatTaskDate(null))
        assertEquals("не дата", formatTaskDate("не дата"))
    }
}
