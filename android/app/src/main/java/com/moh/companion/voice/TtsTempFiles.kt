package com.moh.companion.voice

import java.io.File

/**
 * Временные файлы озвучки в каталоге кэша. Одновременно хранится один файл: новый звук удаляет старые.
 * Вызывать вне главного потока (работа с файлами), предварительно остановив проигрыватель.
 */
class TtsTempFiles(private val dir: File) {

    /** Записывает [bytes] в новый файл и возвращает его. Прежние файлы каталога удаляются. */
    fun write(bytes: ByteArray, container: AudioContainer, nowMs: Long = System.currentTimeMillis()): File {
        dir.mkdirs()
        clearAll()
        val file = File(dir, "tts-$nowMs.${container.extension}")
        file.writeBytes(bytes)
        return file
    }

    /** Удаляет все файлы каталога. Возвращает число удалённых. */
    fun clearAll(): Int {
        val files = dir.listFiles() ?: return 0
        var deleted = 0
        for (f in files) {
            if (f.isFile && f.delete()) deleted++
        }
        return deleted
    }

    /** Удаляет файлы старше [maxAgeMs] по времени изменения. Возвращает число удалённых. */
    fun purgeOlderThan(maxAgeMs: Long, nowMs: Long = System.currentTimeMillis()): Int {
        val files = dir.listFiles() ?: return 0
        var deleted = 0
        for (f in files) {
            if (f.isFile && nowMs - f.lastModified() > maxAgeMs && f.delete()) deleted++
        }
        return deleted
    }
}
