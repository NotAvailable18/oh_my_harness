package com.moh.companion.notify

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.moh.companion.MohApp
import com.moh.companion.data.local.PairingStatus
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import java.io.IOException

/**
 * После перезагрузки поднимает ConnectionService, только если устройство сопряжено и уведомления включены
 * (мастер-выключатель). Иначе сервис не стартует до открытия приложения.
 */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED) return
        val container = (context.applicationContext as MohApp).container
        val pending = goAsync()
        container.appScope.launch {
            try {
                val paired = container.pairingStore.snapshot().status == PairingStatus.PAIRED
                val enabled = container.notifyPrefs.flow.first().masterEnabled
                if (paired && enabled) ConnectionService.start(context)
            } catch (e: IOException) {
                // настройки не прочитаны: сервис поднимется при открытии приложения
            } finally {
                pending.finish()
            }
        }
    }
}
