package com.moh.companion

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.CompositionLocalProvider
import android.content.Intent
import com.moh.companion.notify.NotifyIntents
import com.moh.companion.ui.LocalAppContainer
import com.moh.companion.ui.MohRoot
import com.moh.companion.ui.nav.DeepLinkBus
import com.moh.companion.ui.theme.MohTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // переход из уведомления: при пересоздании (поворот) не повторяем, он уже передан в DeepLinkBus
        if (savedInstanceState == null) NotifyIntents.consume(intent)?.let(DeepLinkBus::post)
        val container = (application as MohApp).container
        setContent {
            MohTheme {
                CompositionLocalProvider(LocalAppContainer provides container) {
                    MohRoot()
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        NotifyIntents.consume(intent)?.let(DeepLinkBus::post)
    }
}
