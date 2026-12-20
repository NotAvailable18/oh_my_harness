package com.moh.companion.data

import com.moh.companion.net.MohHttp
import com.moh.companion.net.dto.Profile
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Профили агента: встроенные и пользовательские. */
class ProfileRepository(private val http: MohHttp) {

    suspend fun list(): List<Profile> = http.call("list_profiles")

    suspend fun save(profile: Profile): Profile = http.call("save_profile", buildJsonObject {
        put("profile", toJsonElement(profile))
    })

    suspend fun delete(id: String): Boolean = http.call("delete_profile", buildJsonObject { put("id", id) })
}
