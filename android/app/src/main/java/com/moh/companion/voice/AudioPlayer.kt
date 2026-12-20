package com.moh.companion.voice

import android.content.Context
import android.net.Uri
import androidx.media3.common.AudioAttributes
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import java.io.File

/**
 * Воспроизведение озвучки через Media3. Все вызовы — из главного потока (ExoPlayer так требует).
 * [onError] получает текст ошибки воспроизведения для показа пользователю.
 */
class AudioPlayer(
    context: Context,
    private val onError: (String) -> Unit = {},
) {
    private val player: ExoPlayer = ExoPlayer.Builder(context.applicationContext).build().apply {
        setAudioAttributes(AudioAttributes.DEFAULT, true)
        addListener(object : Player.Listener {
            override fun onPlayerError(error: PlaybackException) {
                onError(error.message ?: "ошибка воспроизведения")
            }
        })
    }

    /** Заменяет текущий трек файлом [file] и запускает воспроизведение. */
    fun play(file: File, container: AudioContainer) {
        val item = MediaItem.Builder()
            .setUri(Uri.fromFile(file))
            .setMimeType(container.mimeType)
            .build()
        player.stop()
        player.setMediaItem(item)
        player.prepare()
        player.playWhenReady = true
    }

    fun stop() {
        player.stop()
        player.clearMediaItems()
    }

    fun release() {
        player.release()
    }
}
