package com.moh.companion.pairing

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat

/**
 * Разрешение доступа к локальной сети. Начиная с Android 17 (API 37) система блокирует
 * приложениям с targetSdk 37 и выше доступ к LAN без этого runtime-разрешения: подключения
 * приложения к адресам локальной сети молча не проходят (таймаут TCP без ошибки сети).
 * Объявляется в манифесте и запрашивается в UI до сопряжения. На Android 16 и ниже
 * принуждение не включено, поэтому там разрешение не требуется.
 */
const val LOCAL_NETWORK_PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"

/** Нужно ли проверять разрешение на этой версии системы. */
fun localNetworkPermissionRequired(): Boolean = Build.VERSION.SDK_INT >= 37

/** Может ли приложение работать с локальной сетью: разрешение выдано или не требуется. */
fun hasLocalNetworkPermission(context: Context): Boolean =
    !localNetworkPermissionRequired() ||
        ContextCompat.checkSelfPermission(context, LOCAL_NETWORK_PERMISSION) ==
            PackageManager.PERMISSION_GRANTED
