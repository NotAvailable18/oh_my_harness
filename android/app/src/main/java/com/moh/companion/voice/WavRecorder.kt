package com.moh.companion.voice

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * Запись с микрофона: 16 кГц, моно, PCM16. Вызывающий код должен проверить RECORD_AUDIO до [start],
 * иначе [start] бросит SecurityException. Чтение идёт в фоне, [stop] возвращает накопленный PCM.
 */
class WavRecorder(
    private val scope: CoroutineScope,
    maxSeconds: Int = VoiceFormat.MAX_SECONDS,
) {
    private val capacityBytes = maxSeconds * VoiceFormat.BYTES_PER_SECOND
    private var record: AudioRecord? = null
    private var accumulator: PcmAccumulator? = null
    private var job: Job? = null

    @Volatile
    private var stopRequested = false

    /** Запускает запись. Бросает исключение, если микрофон недоступен или разрешение не выдано. */
    @SuppressLint("MissingPermission")
    fun start() {
        check(job == null) { "recording is already running" }
        val minBuffer = AudioRecord.getMinBufferSize(
            VoiceFormat.SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        check(minBuffer > 0) { "device does not support 16 kHz recording" }
        val chunkBytes = VoiceFormat.BYTES_PER_SECOND / 10 // блоки по 100 мс
        val audio = AudioRecord(
            MediaRecorder.AudioSource.VOICE_RECOGNITION,
            VoiceFormat.SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
            maxOf(minBuffer, chunkBytes * 4),
        )
        if (audio.state != AudioRecord.STATE_INITIALIZED) {
            audio.release()
            error("microphone is not available")
        }
        val acc = PcmAccumulator(capacityBytes)
        record = audio
        accumulator = acc
        stopRequested = false
        audio.startRecording()
        job = scope.launch(Dispatchers.IO) {
            val chunk = ByteArray(chunkBytes)
            while (isActive && !stopRequested && !acc.isFull) {
                // после abort() буфер освобождён: чтение может бросить, это штатный конец записи
                val n = runCatching { audio.read(chunk, 0, chunk.size) }.getOrDefault(-1)
                if (n <= 0) break
                acc.append(chunk, n)
            }
        }
    }

    /** Останавливает запись и возвращает PCM16. Пустой массив, если запись не велась. */
    suspend fun stop(): ByteArray {
        val running = job ?: return ByteArray(0)
        stopRequested = true
        running.join()
        val pcm = accumulator?.toByteArray() ?: ByteArray(0)
        release()
        return pcm
    }

    /** Немедленно прекращает запись без результата. Для onCleared, где нельзя ждать. */
    fun abort() {
        stopRequested = true
        job?.cancel()
        release()
    }

    private fun release() {
        val audio = record
        record = null
        accumulator = null
        job = null
        if (audio != null) {
            try {
                audio.stop()
            } catch (e: IllegalStateException) {
                // уже остановлен или не запущен: освобождаем всё равно
            }
            audio.release()
        }
    }
}
