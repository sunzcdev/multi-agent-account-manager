package com.ldjx.accountmanager

import android.content.Context
import android.net.Uri
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.ValueCallback
import android.webkit.WebStorage
import androidx.webkit.WebViewFeature
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.KeyStore
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Single-profile fallback for devices whose system WebView does not expose
 * AndroidX MULTI_PROFILE (e.g. Huawei WebView 114 on HarmonyOS 4.x, where no
 * Google WebView / Chrome provider is installed either).
 *
 * The default WebView profile is shared, so accounts are isolated serially:
 * before switching accounts the current owner's cookies (for its allowed
 * hosts) are snapshotted to an app-private AES-GCM encrypted file, all
 * cookies and non-local web storage are wiped, and the target account's
 * snapshot is injected. The persisted owner marker is cleared before the
 * wipe and only set to the target after injection, so a crash mid-switch
 * forces a wipe+inject on next open instead of silently mixing accounts.
 *
 * Known degradation vs MULTI_PROFILE: localStorage/IndexedDB are cleared on
 * every account switch (only cookies survive via snapshot), and only one
 * account session can be live at a time. Callers must surface this to the
 * user; this store never falls back silently.
 */
internal object FallbackProfileStore {
    private const val PREFS_NAME = "maam_fallback_profile"
    private const val KEY_OWNER_UUID = "owner_uuid"
    private const val KEY_OWNER_PROVIDER = "owner_provider"
    private const val KEY_OWNER_HOSTS = "owner_hosts"
    private const val SNAPSHOT_DIR = "fallback_profiles"
    private const val KEY_ALIAS = "maam_fallback_snapshot"
    private const val SNAPSHOT_MAX_AGE_SECS = 30L * 86400L

    data class CookieSpec(
        val name: String,
        val value: String,
        val domain: String,
        val path: String = "/",
        val secure: Boolean = true,
        val httpOnly: Boolean = false,
        val sameSite: String? = null,
        val maxAgeSecs: Long? = SNAPSHOT_MAX_AGE_SECS,
    )

    fun multiProfileSupported(): Boolean =
        WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)

    fun isFallback(): Boolean = !multiProfileSupported()

    private fun prefs(context: Context) =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun ownerUuid(context: Context): String =
        prefs(context).getString(KEY_OWNER_UUID, "") ?: ""

    private fun ownerHosts(context: Context): List<String> {
        val raw = prefs(context).getString(KEY_OWNER_HOSTS, "") ?: ""
        if (raw.isBlank()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).map { arr.optString(it) }.filter { it.isNotBlank() }
        }.getOrDefault(emptyList())
    }

    private fun setOwner(context: Context, uuid: String, providerId: String, hosts: List<String>) {
        // commit(), not apply(): the owner marker is the anti-mixing guard and
        // must survive a crash between wipe and inject.
        prefs(context).edit()
            .putString(KEY_OWNER_UUID, uuid)
            .putString(KEY_OWNER_PROVIDER, providerId)
            .putString(KEY_OWNER_HOSTS, JSONArray(hosts).toString())
            .commit()
    }

    private fun snapshotFile(context: Context, uuid: String): File {
        val safe = uuid.replace(Regex("[^A-Za-z0-9._-]"), "_")
        val dir = File(context.applicationContext.filesDir, SNAPSHOT_DIR)
        if (!dir.exists()) dir.mkdirs()
        return File(dir, "$safe.bin")
    }

    fun profileNames(context: Context): List<String> {
        val names = LinkedHashSet<String>()
        val dir = File(context.applicationContext.filesDir, SNAPSHOT_DIR)
        dir.listFiles()?.forEach { file ->
            if (file.name.endsWith(".bin")) names.add(file.name.removeSuffix(".bin"))
        }
        ownerUuid(context).takeIf { it.isNotBlank() }?.let { names.add(it) }
        return names.toList()
    }

    fun hasProfile(context: Context, uuid: String): Boolean =
        ownerUuid(context) == uuid || snapshotFile(context, uuid).exists()

    // --- encrypted snapshot IO -------------------------------------------------

    private fun secretKey(): SecretKey {
        val keyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (keyStore.getEntry(KEY_ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(
            KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build(),
        )
        return generator.generateKey()
    }

    fun writeSnapshot(context: Context, uuid: String, cookies: List<CookieSpec>): Boolean {
        return try {
            val arr = JSONArray()
            for (cookie in cookies) {
                arr.put(
                    JSONObject().apply {
                        put("name", cookie.name)
                        put("value", cookie.value)
                        put("domain", cookie.domain)
                        put("path", cookie.path)
                        put("secure", cookie.secure)
                        put("httpOnly", cookie.httpOnly)
                        cookie.sameSite?.let { put("sameSite", it) }
                        cookie.maxAgeSecs?.let { put("maxAgeSecs", it) }
                    },
                )
            }
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, secretKey())
            val iv = cipher.iv
            val body = cipher.doFinal(arr.toString().toByteArray(Charsets.UTF_8))
            val file = snapshotFile(context, uuid)
            val tmp = File(file.parentFile, file.name + ".tmp")
            tmp.outputStream().use { out ->
                out.write(iv.size)
                out.write(iv)
                out.write(body)
            }
            if (!tmp.renameTo(file)) {
                tmp.copyTo(file, overwrite = true)
                tmp.delete()
            }
            true
        } catch (_: Throwable) {
            false
        }
    }

    fun readSnapshot(context: Context, uuid: String): List<CookieSpec> {
        val file = snapshotFile(context, uuid)
        if (!file.exists()) return emptyList()
        return try {
            val bytes = file.readBytes()
            if (bytes.size < 2) return emptyList()
            val ivSize = bytes[0].toInt()
            if (ivSize <= 0 || bytes.size <= 1 + ivSize) return emptyList()
            val iv = bytes.copyOfRange(1, 1 + ivSize)
            val body = bytes.copyOfRange(1 + ivSize, bytes.size)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(128, iv))
            val arr = JSONArray(String(cipher.doFinal(body), Charsets.UTF_8))
            (0 until arr.length()).mapNotNull { i ->
                val obj = arr.optJSONObject(i) ?: return@mapNotNull null
                val name = obj.optString("name")
                if (name.isBlank()) return@mapNotNull null
                CookieSpec(
                    name = name,
                    value = obj.optString("value"),
                    domain = obj.optString("domain"),
                    path = obj.optString("path", "/").ifBlank { "/" },
                    secure = obj.optBoolean("secure", true),
                    httpOnly = obj.optBoolean("httpOnly", false),
                    sameSite = obj.optString("sameSite").takeIf { it.isNotBlank() },
                    maxAgeSecs = if (obj.has("maxAgeSecs")) obj.optLong("maxAgeSecs") else null,
                )
            }
        } catch (_: Throwable) {
            // Unreadable snapshot (e.g. key invalidated) behaves as "no saved
            // login": the user signs in again, accounts never mix.
            emptyList()
        }
    }

    fun mergeSnapshot(context: Context, uuid: String, cookies: List<CookieSpec>): Boolean {
        val merged = LinkedHashMap<String, CookieSpec>()
        for (cookie in readSnapshot(context, uuid)) {
            merged["${cookie.name}|${cookie.domain.lowercase()}|${cookie.path}"] = cookie
        }
        for (cookie in cookies) {
            merged["${cookie.name}|${cookie.domain.lowercase()}|${cookie.path}"] = cookie
        }
        return writeSnapshot(context, uuid, merged.values.toList())
    }

    // --- live default-profile cookie handling ----------------------------------

    private fun normalizeHost(raw: String): String =
        raw.trim().trimStart('.').lowercase()

    fun captureLiveCookies(hosts: List<String>): List<CookieSpec> {
        val cookieManager = CookieManager.getInstance()
        val captured = LinkedHashMap<String, CookieSpec>()
        for (rawHost in hosts) {
            val host = normalizeHost(rawHost)
            if (host.isEmpty() || host.contains('/') || host.contains(' ')) continue
            val header = cookieManager.getCookie("https://$host/") ?: continue
            for (pair in header.split(';')) {
                val trimmed = pair.trim()
                val eq = trimmed.indexOf('=')
                if (eq <= 0) continue
                val name = trimmed.substring(0, eq).trim()
                val value = trimmed.substring(eq + 1).trim()
                if (name.isEmpty()) continue
                val domain = if (name.startsWith("__Host-")) host else ".$host"
                captured["$name|$domain"] = CookieSpec(name = name, value = value, domain = domain)
            }
        }
        return captured.values.toList()
    }

    /** Snapshot the current owner's live cookies. Returns false only when the
     *  owner had cookies that could not be persisted (caller must not wipe). */
    fun snapshotCurrentOwner(context: Context): Boolean {
        val owner = ownerUuid(context)
        if (owner.isBlank()) return true
        val cookies = captureLiveCookies(ownerHosts(context))
        if (cookies.isEmpty()) return true
        return writeSnapshot(context, owner, cookies)
    }

    fun injectLiveCookies(cookies: List<CookieSpec>, onDone: () -> Unit) {
        if (cookies.isEmpty()) {
            onDone()
            return
        }
        val cookieManager = CookieManager.getInstance()
        cookieManager.setAcceptCookie(true)
        val remaining = AtomicInteger(cookies.size)
        for (cookie in cookies) {
            val bareHost = normalizeHost(cookie.domain)
            val targetUrl = if (bareHost.isNotEmpty() && !bareHost.contains('/') && !bareHost.contains(' ')) {
                "https://$bareHost/"
            } else {
                "https://localhost/"
            }
            val sb = StringBuilder()
            sb.append(cookie.name).append('=').append(cookie.value)
            if (!cookie.name.startsWith("__Host-") && cookie.domain.trim().startsWith(".")) {
                sb.append("; Domain=").append(cookie.domain.trim().lowercase())
            }
            sb.append("; Path=").append(cookie.path.ifBlank { "/" })
            val maxAge = (cookie.maxAgeSecs ?: SNAPSHOT_MAX_AGE_SECS).coerceIn(60L, 365L * 86400L)
            sb.append("; Max-Age=").append(maxAge)
            if (cookie.secure) sb.append("; Secure")
            if (cookie.httpOnly) sb.append("; HttpOnly")
            when (cookie.sameSite?.trim()?.lowercase()) {
                "lax" -> sb.append("; SameSite=Lax")
                "strict" -> sb.append("; SameSite=Strict")
                "none", "no_restriction" -> sb.append("; SameSite=None")
            }
            cookieManager.setCookie(targetUrl, sb.toString()) {
                if (remaining.decrementAndGet() == 0) {
                    cookieManager.flush()
                    onDone()
                }
            }
        }
    }

    /** Wipe live cookies + web storage, preserving the app's own local UI
     *  origins (tauri.localhost / localhost) so manager preferences survive. */
    fun wipeLiveProfile(onDone: () -> Unit) {
        val cookieManager = CookieManager.getInstance()
        cookieManager.removeAllCookies {
            cookieManager.flush()
            runCatching { GeolocationPermissions.getInstance().clearAll() }
            try {
                WebStorage.getInstance().getOrigins(
                    ValueCallback { origins: Map<*, *>? ->
                        origins?.keys?.forEach { key ->
                            val origin = key?.toString().orEmpty()
                            val host = runCatching { Uri.parse(origin).host?.lowercase() }.getOrNull()
                            if (host != null && host != "tauri.localhost" &&
                                host != "localhost" && host != "127.0.0.1"
                            ) {
                                runCatching { WebStorage.getInstance().deleteOrigin(origin) }
                            }
                        }
                        onDone()
                    },
                )
            } catch (_: Throwable) {
                onDone()
            }
        }
    }

    /**
     * Make the shared default profile belong to [uuid] before its page loads.
     * Same owner: keep live state. Different/unknown owner: snapshot previous,
     * clear owner marker, wipe, inject target snapshot, then mark owner.
     */
    fun prepareForAccount(
        context: Context,
        uuid: String,
        providerId: String,
        allowedHosts: List<String>,
        onReady: () -> Unit,
        onError: (String) -> Unit,
    ) {
        if (ownerUuid(context) == uuid) {
            setOwner(context, uuid, providerId, allowedHosts)
            onReady()
            return
        }
        if (!snapshotCurrentOwner(context)) {
            onError(
                AccountSessionLanguage.text(
                    "单资料降级：当前账号登录态快照保存失败，已阻止切号以免丢失",
                    "Single-profile fallback: failed to snapshot current account, switch blocked",
                ),
            )
            return
        }
        setOwner(context, "", "", emptyList())
        wipeLiveProfile {
            injectLiveCookies(readSnapshot(context, uuid)) {
                setOwner(context, uuid, providerId, allowedHosts)
                onReady()
            }
        }
    }

    fun deleteProfile(context: Context, uuid: String, onDone: () -> Unit) {
        runCatching { snapshotFile(context, uuid).delete() }
        if (ownerUuid(context) == uuid) {
            setOwner(context, "", "", emptyList())
            wipeLiveProfile(onDone)
        } else {
            onDone()
        }
    }

    fun cookieHeaderFor(context: Context, uuid: String, url: String): String? {
        if (ownerUuid(context) == uuid) {
            return CookieManager.getInstance().getCookie(url)
        }
        val host = runCatching { Uri.parse(url).host?.lowercase() }.getOrNull() ?: return null
        val pairs = readSnapshot(context, uuid)
            .filter { cookie ->
                val domain = normalizeHost(cookie.domain)
                domain.isNotEmpty() && (host == domain || host.endsWith(".$domain"))
            }
            .map { "${it.name}=${it.value}" }
        return pairs.takeIf { it.isNotEmpty() }?.joinToString("; ")
    }

    fun exportCookies(
        context: Context,
        uuid: String,
        allowedHosts: List<String>,
        urls: List<String>,
    ): List<CookieSpec> {
        val allowedSet = allowedHosts.map { normalizeHost(it) }.filter { it.isNotEmpty() }.toSet()
        if (ownerUuid(context) != uuid) {
            return readSnapshot(context, uuid).filter { cookie ->
                val domain = normalizeHost(cookie.domain)
                domain.isNotEmpty() && allowedSet.any { allowed ->
                    domain == allowed || domain.endsWith(".$allowed") || allowed.endsWith(".$domain")
                }
            }
        }
        val cookieManager = CookieManager.getInstance()
        val exported = LinkedHashMap<String, CookieSpec>()
        for (rawUrl in urls) {
            val url = rawUrl.trim()
            if (url.isEmpty()) continue
            val host = runCatching { Uri.parse(url).host?.lowercase()?.trimStart('.') }.getOrNull()
            if (host.isNullOrEmpty()) continue
            val header = cookieManager.getCookie(url) ?: continue
            for (pair in header.split(';')) {
                val trimmed = pair.trim()
                val eq = trimmed.indexOf('=')
                if (eq <= 0) continue
                val name = trimmed.substring(0, eq).trim()
                val value = trimmed.substring(eq + 1).trim()
                if (name.isEmpty()) continue
                val domain = if (!name.startsWith("__Host-") && allowedSet.contains(host)) ".$host" else host
                exported["$host|$name"] = CookieSpec(
                    name = name,
                    value = value,
                    domain = domain,
                    secure = url.startsWith("https://", ignoreCase = true),
                    maxAgeSecs = 604800L,
                )
            }
        }
        return exported.values.toList()
    }

    /** Import into the account's snapshot; inject live only when that account
     *  currently owns the shared profile (never into another account's page). */
    fun importCookies(
        context: Context,
        uuid: String,
        cookies: List<CookieSpec>,
        onDone: (Boolean) -> Unit,
    ) {
        if (!mergeSnapshot(context, uuid, cookies)) {
            onDone(false)
            return
        }
        if (ownerUuid(context) == uuid) {
            injectLiveCookies(cookies) { onDone(true) }
        } else {
            onDone(true)
        }
    }
}
