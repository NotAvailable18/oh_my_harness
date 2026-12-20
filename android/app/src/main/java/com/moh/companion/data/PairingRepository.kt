package com.moh.companion.data

import com.moh.companion.net.MohEndpoint
import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.HealthResponse
import com.moh.companion.net.dto.PairCompleteRequest
import com.moh.companion.net.dto.PairCompleteResponse
import kotlinx.serialization.json.JsonObject

/** Сопряжение: health, pair/complete, pair/forget. */
class PairingRepository(private val paired: MohHttp) {

    /** `GET /api/health`: открытый маршрут, токен не нужен. */
    suspend fun health(endpoint: MohEndpoint): HealthResponse =
        MohHttp.forEndpoint(endpoint).get("health")

    /** `POST /api/pair/complete` на закреплённом эндпоинте, без токена. */
    suspend fun complete(endpoint: MohEndpoint, request: PairCompleteRequest): PairCompleteResponse =
        MohHttp.forEndpoint(endpoint).call("pair/complete", toJsonObject(request))

    /** `POST /api/pair/forget` с Bearer: отзывает собственный токен на ПК. */
    suspend fun forget(): JsonObject = paired.call("pair/forget")
}
