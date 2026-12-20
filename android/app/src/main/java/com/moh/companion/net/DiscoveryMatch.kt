package com.moh.companion.net

/**
 * Чистая логика mDNS-поиска ПК, без Android API: проверяется обычными JVM-тестами.
 * Доверие держится на отпечатке: объявление принимается, только если TXT `fp` совпадает с закреплённым отпечатком.
 * Адрес сам по себе доверия не даёт: подключение всё равно проходит TLS-закрепление.
 */
object DiscoveryMatch {
    /** Тип сервиса, который объявляет ПК (mDNS `_moh._tcp.local.`). */
    const val SERVICE_TYPE = "_moh._tcp."
    const val TXT_FINGERPRINT = "fp"
    const val TXT_NAME = "name"

    /**
     * Отпечаток в нижнем регистре, если это ровно 64 hex-символа (SHA-256 листового сертификата).
     * Пробелы по краям убираются. Короткий отпечаток (16 из ручного ввода), пустая строка и мусор дают null.
     */
    fun normalizeFingerprint(raw: String?): String? {
        val s = raw?.trim()?.lowercase() ?: return null
        if (s.length != PinnedTls.FULL_LENGTH) return null
        return if (s.all { it in '0'..'9' || it in 'a'..'f' }) s else null
    }

    /** Совпадение TXT `fp` с закреплённым отпечатком без учёта регистра. Оба значения должны быть полными отпечатками. */
    fun isMatch(txtFingerprint: String?, pinnedFingerprint: String?): Boolean {
        val txt = normalizeFingerprint(txtFingerprint) ?: return false
        val pinned = normalizeFingerprint(pinnedFingerprint) ?: return false
        return txt == pinned
    }

    /**
     * Первый пригодный IPv4-адрес из списка, в порядке поступления. IPv6 пропускается: приложение подключается по IPv4.
     * Не годятся: link-local 169.254.0.0/16 и loopback 127.0.0.0/8, а также 0.0.0.0/8, multicast и зарезервированные
     * адреса (224.0.0.0 и выше, включая широковещательный 255.255.255.255).
     */
    fun chooseHost(addresses: List<String>): String? =
        addresses.firstNotNullOfOrNull { candidate -> candidate.trim().takeIf { isUsableIpv4(it) } }

    internal fun isUsableIpv4(address: String): Boolean {
        val o = parseIpv4(address) ?: return false
        return when {
            o[0] == 0 || o[0] == 127 -> false    // «этот» сети и loopback
            o[0] == 169 && o[1] == 254 -> false  // link-local
            o[0] >= 224 -> false                 // multicast и зарезервированные, включая broadcast
            else -> true
        }
    }

    /** Строгая dotted-quad запись: четыре десятичных октета 0..255, без пробелов и ведущих нулей. */
    private fun parseIpv4(address: String): IntArray? {
        val parts = address.split('.')
        if (parts.size != 4) return null
        val out = IntArray(4)
        for ((i, part) in parts.withIndex()) {
            if (part.isEmpty() || part.length > 3 || !part.all { it in '0'..'9' }) return null
            if (part.length > 1 && part[0] == '0') return null
            val v = part.toInt()
            if (v > 255) return null
            out[i] = v
        }
        return out
    }

    /**
     * Решение по одному разрешённому объявлению. Возвращает ПК, если TXT `fp` совпал с закреплённым отпечатком,
     * порт валиден и есть пригодный IPv4-адрес; иначе null. Имя берётся из TXT `name`, если оно непустое.
     */
    fun match(
        pinnedFingerprint: String,
        txt: Map<String, ByteArray?>,
        port: Int,
        addresses: List<String>,
    ): DiscoveredPc? {
        val pinned = normalizeFingerprint(pinnedFingerprint) ?: return null
        if (!isMatch(txt.txtField(TXT_FINGERPRINT), pinned)) return null
        if (port !in 1..65535) return null
        val host = chooseHost(addresses) ?: return null
        val name = txt.txtField(TXT_NAME)?.trim()?.takeIf { it.isNotEmpty() }
        return DiscoveredPc(host = host, port = port, fingerprint = pinned, name = name)
    }

    /** UTF-8 значение TXT-записи. Отсутствие и пустая строка дают null. */
    fun txtValue(bytes: ByteArray?): String? = bytes?.toString(Charsets.UTF_8)?.takeIf { it.isNotEmpty() }

    /** Ключи TXT сравниваются без учёта регистра, как того требует DNS-SD. */
    private fun Map<String, ByteArray?>.txtField(key: String): String? =
        entries.firstOrNull { it.key.equals(key, ignoreCase = true) }?.value?.let { txtValue(it) }
}
