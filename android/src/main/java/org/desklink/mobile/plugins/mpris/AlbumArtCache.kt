/*
 * SPDX-FileCopyrightText: 2017 Matthijs Tijink <matthijstijink@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/
package org.desklink.mobile.plugins.mpris

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.ConnectivityManager
import android.net.Uri
import android.util.Log
import androidx.annotation.WorkerThread
import androidx.collection.LruCache
import androidx.core.content.getSystemService
import androidx.core.net.ConnectivityManagerCompat
import androidx.core.net.toUri
import com.jakewharton.disklrucache.DiskLruCache
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import org.desklink.mobile.NetworkPacket.Payload
import org.desklink.mobile.BuildConfig
import org.desklink.mobile.helpers.isPrivateAddress
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLDecoder
import java.security.MessageDigest
import java.util.concurrent.CopyOnWriteArrayList

/**
 * Handles the cache for album art
 */
internal object AlbumArtCache {
    /**
     * An in-memory cache for album art bitmaps. Holds at most 10 entries (to prevent too much memory usage)
     * Also remembers failure to fetch urls.
     */
    private val memoryCache = LruCache<String, MemoryCacheItem>(10)

    /**
     * An on-disk cache for album art bitmaps.
     */
    private lateinit var diskCache: DiskLruCache

    /**
     * Used to check if the connection is metered
     */
    private lateinit var connectivityManager: ConnectivityManager

    /**
     * A list of urls yet to be fetched.
     */
    private val fetchUrlList = ArrayList<Uri>()

    /**
     * A list of urls currently being fetched
     */
    private val isFetchingList = java.util.concurrent.ConcurrentHashMap.newKeySet<Uri>()

    /**
     * A integer indicating how many fetches are in progress.
     */
    private val numFetching = java.util.concurrent.atomic.AtomicInteger()

    /**
     * A list of plugins to notify on fetched album art
     */
    private val registeredPlugins = CopyOnWriteArrayList<MprisPlugin>()

    @JvmStatic
    val ALLOWED_SCHEMES = listOf("http", "https", "file", "kdeconnect")

    /**
     * A list of art url schemes that require a fetch from remote side.
     */
    @JvmStatic
    private val REMOTE_FETCH_SCHEMES = listOf("file", "kdeconnect")

    /** Largest album art this will store. Comfortably above any real cover. */
    private const val MAX_ALBUM_ART_BYTES = 8L * 1024 * 1024

    /** Cover art is shown at most notification/card size: decoded no larger than this side. */
    private const val MAX_DECODED_SIDE = 1024

    private val cacheScope = CoroutineScope(Dispatchers.IO + SupervisorJob() + org.desklink.mobile.helpers.Guarded.handler("album-art"))

    /**
     * Initializes the disk cache. Needs to be called at least once before trying to use the cache
     *
     * @param context The context
     */
    @JvmStatic
    fun initializeDiskCache(context: Context) {
        if (this::diskCache.isInitialized) return
        val cacheDir = File(context.cacheDir, "album_art")
        try {
            //Initialize the disk cache with a limit of 5 MB storage (fits ~830 images, taking Spotify as reference)
            diskCache = DiskLruCache.open(cacheDir, BuildConfig.VERSION_CODE, 1, 1000 * 1000 * 5.toLong())
        } catch (e: IOException) {
            Log.e("DeskLink/Mpris/AlbumArtCache", "Could not open the album art disk cache!", e)
        }
        connectivityManager = context.applicationContext.getSystemService()!!
    }

    /**
     * Registers a mpris plugin, such that it gets notified of fetched album art
     *
     * @param mpris The mpris plugin
     */
    @JvmStatic
    fun registerPlugin(mpris: MprisPlugin) {
        registeredPlugins.add(mpris)
    }

    /**
     * Deregister a mpris plugin
     *
     * @param mpris The mpris plugin
     */
    @JvmStatic
    fun deregisterPlugin(mpris: MprisPlugin?) {
        registeredPlugins.remove(mpris)
    }

    /**
     * Get the album art for the given url. Currently only handles http(s) urls.
     * If it's not in the cache, will initiate a request to fetch it.
     *
     * @param albumUrl The album art url
     * @return A bitmap for the album art. Can be null if not (yet) found
     */
    @JvmStatic
    fun getAlbumArt(albumUrl: String?, plugin: MprisPlugin, player: String?): Bitmap? {
        //If the url is invalid, return "no album art"
        if (albumUrl.isNullOrEmpty()) {
            return null
        }
        val url = albumUrl.toUri()

        //We currently only support http(s), file, and kdeconnect urls
        if (url.scheme !in ALLOWED_SCHEMES) {
            return null
        }

        //First, check the in-memory cache
        val albumItem = memoryCache[albumUrl]
        if (albumItem != null) {
            //Do not retry failed fetches
            return if (albumItem.failedFetch) {
                null
            } else {
                albumItem.albumArt
            }
        }

        //If not found, check the disk cache
        if (!this::diskCache.isInitialized) {
            Log.e("DeskLink/Mpris/AlbumArtCache", "The disk cache is not initialized!")
            return null
        }
        // Off the calling thread (Home's composition reaches here): opening and decoding a cached file is disk work. The plugins are
        // told when the cover is in memory, as for a fetch.
        if (loading.add(albumUrl)) {
            cacheScope.launch {
                try {
                    loadOrFetch(albumUrl, url, plugin, player)
                } finally {
                    loading.remove(albumUrl)
                }
            }
        }
        return null
    }

    /** Covers being read from disk (or queued for a fetch) right now, so a recomposition does not start a second read. */
    private val loading = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()

    @WorkerThread
    private fun loadOrFetch(albumUrl: String, url: Uri, plugin: MprisPlugin, player: String?) {
        try {
            val item = diskCache[urlToDiskCacheKey(albumUrl)]
            if (item != null) {
                // Bounded like every other decode: a cached file may be any size up to 8 MB.
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                item.getInputStream(0).buffered().use { BitmapFactory.decodeStream(it, null, bounds) }
                item.close()
                var sample = 1
                while (maxOf(bounds.outWidth, bounds.outHeight) / sample > MAX_DECODED_SIDE) sample *= 2
                val result = diskCache[urlToDiskCacheKey(albumUrl)]?.let { again ->
                    again.getInputStream(0).buffered().use { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = sample }) }
                        .also { again.close() }
                }
                val memItem = MemoryCacheItem()
                if (result != null) {
                    memItem.failedFetch = false
                    memItem.albumArt = result
                } else {
                    //Invalid bitmap, so remember it as a "failed fetch" and remove it from the disk cache
                    memItem.failedFetch = true
                    memItem.albumArt = null
                    diskCache.remove(urlToDiskCacheKey(albumUrl))
                    Log.d("DeskLink/Mpris/AlbumArtCache", "Invalid image: $albumUrl")
                }
                memoryCache.put(albumUrl, memItem)
                if (result != null) registeredPlugins.forEach { it.fetchedAlbumArt(albumUrl) }
                return
            }
        } catch (e: IOException) {
            return
        }

        /* If not found, we have not tried fetching it (recently), or a fetch is in-progress.
           Either way, just add it to the fetch queue and starting fetching it if no fetch is running. */
        if (url.scheme in REMOTE_FETCH_SCHEMES) {
            //Special-case file or kdeconnect, since we need to fetch it from the remote
            if (url in isFetchingList) return
            if (!plugin.askTransferAlbumArt(albumUrl, player)) {
                //It doesn't support transferring the art, so mark it as failed in the memory cache
                memoryCache.put(url.toString(), MemoryCacheItem(true))
            }
        } else {
            fetchUrl(url)
        }
    }

    /**
     * Fetches an album art url and puts it in the cache
     *
     * @param url The url
     */
    private fun fetchUrl(url: Uri) {
        //We need the disk cache for this
        if (!this::diskCache.isInitialized) {
            Log.e("DeskLink/Mpris/AlbumArtCache", "The disk cache is not initialized!")
            return
        }
        if (ConnectivityManagerCompat.isActiveNetworkMetered(connectivityManager)) {
            //Only download art on unmetered networks (wifi etc.)
            return
        }

        //Only fetch an URL if we're not fetching it already
        synchronized(fetchUrlList) {
            if (url in fetchUrlList || url in isFetchingList) {
                return
            }
            fetchUrlList.add(url)
        }
        initiateFetch()
    }

    /**
     * Does the actual fetching and makes sure only not too many fetches are running at the same time
     */
    private fun initiateFetch() {
        var url : Uri
        synchronized(fetchUrlList) {
            if (numFetching.get() >= 2 || fetchUrlList.isEmpty()) return
            //Fetch the last-requested url first, it will probably be needed first
            url = fetchUrlList.last()
            //Remove the url from the to-fetch list
            fetchUrlList.remove(url)
            // Counted under the same lock that checked the bound.
            numFetching.incrementAndGet()
            isFetchingList.add(url)
        }
        if (url.scheme in REMOTE_FETCH_SCHEMES) {
            throw AssertionError("Only http(s) urls should be possible here!")
        }

        try {
            val cacheItem = diskCache.edit(urlToDiskCacheKey(url.toString()))
            if (cacheItem == null) {
                Log.e("DeskLink/Mpris/AlbumArtCache",
                        "Two disk cache edits happened at the same time, should be impossible!")
                fetchEnded(url)
                return
            }

            //Do the actual fetch in the background
            cacheScope.launch { fetchURL(url, null, cacheItem) }
        } catch (e: IOException) {
            Log.e("DeskLink/Mpris/AlbumArtCache", "Problems with the disk cache", e)
            fetchEnded(url)
        }
    }

    /**
     * The disk cache requires mostly alphanumeric characters, and at most 64 characters.
     * So hash the url to get a valid key
     *
     * @param url The url
     * @return A valid disk cache key
     */
    private fun urlToDiskCacheKey(url: String): String {
        return MessageDigest.getInstance("MD5").digest(url.toByteArray())
                .joinToString(separator = "") { String.format("%02x", it) }
    }

    /**
     * Transfer an asked-for album art payload to the disk cache.
     *
     * @param albumUrl The url of the album art (must be one of the [REMOTE_FETCH_SCHEMES])
     * @param payload  The payload input stream
     */
    @JvmStatic
    fun payloadToDiskCache(albumUrl: String, payload: Payload?) {
        //We need the disk cache for this
        if (payload == null) {
            return
        }
        if (!this::diskCache.isInitialized) {
            Log.e("DeskLink/Mpris/AlbumArtCache", "The disk cache is not initialized!")
            payload.close()
            return
        }
        val url = albumUrl.toUri()
        if (url.scheme !in REMOTE_FETCH_SCHEMES) {
            //Shouldn't happen (checked on receival of the url), but just to be sure
            Log.e("DeskLink/Mpris/AlbumArtCache", "Got invalid art url with payload: $albumUrl")
            payload.close()
            return
        }

        //Only fetch the URL if we're not fetching it already
        if (url in isFetchingList) {
            payload.close()
            return
        }

        //Check if we already have this art
        try {
            if (memoryCache[albumUrl] != null || diskCache[urlToDiskCacheKey(albumUrl)] != null) {
                payload.close()
                return
            }
        } catch (e: IOException) {
            Log.e("DeskLink/Mpris/AlbumArtCache", "Disk cache problem!", e)
            payload.close()
            return
        }

        //Add it to the currently-fetching list
        if (!isFetchingList.add(url)) {
            payload.close()
            return
        }
        numFetching.incrementAndGet()
        try {
            val cacheItem = diskCache.edit(urlToDiskCacheKey(url.toString()))
            if (cacheItem == null) {
                Log.e("DeskLink/Mpris/AlbumArtCache",
                        "Two disk cache edits happened at the same time, should be impossible!")
                fetchEnded(url)
                payload.close()
                return
            }

            //Do the actual fetch in the background
            cacheScope.launch { fetchURL(url, payload, cacheItem) }
        } catch (e: IOException) {
            Log.e("DeskLink/Mpris/AlbumArtCache", "Problems with the disk cache", e)
            fetchEnded(url)
            payload.close()
        }
    }

    /** A fetch is over on any exit: the url may be fetched again and its slot is free. */
    private fun fetchEnded(url: Uri) {
        isFetchingList.remove(url)
        numFetching.decrementAndGet()
    }

    private class MemoryCacheItem(var failedFetch: Boolean = false, var albumArt: Bitmap? = null)

    /**
     * Initialize an url fetch
     *
     * @param url          The url being fetched
     * @param payload      A NetworkPacket Payload (if from the connected device). null if fetched from http(s)
     * @param cacheItem    The disk cache item to edit
     */
    @WorkerThread
    private fun fetchURL(url: Uri, payload: Payload?, cacheItem: DiskLruCache.Editor) {
        try {
            //See if we need to open a http(s) connection here, or if we use a payload input stream
            val inputStream = payload?.inputStream ?: openHttp(url)
            val buffer = ByteArray(4096)
            var bytesRead: Int
            val output = cacheItem.newOutputStream(0)
            if (inputStream != null) {
                // Bounded. The disk cache's 5 MB limit only trims *after*
                // commit, so an unbounded copy let a peer-chosen URL write
                // arbitrarily many gigabytes into cacheDir first.
                var written = 0L
                while (inputStream.read(buffer).also { bytesRead = it } != -1) {
                    written += bytesRead
                    if (written > MAX_ALBUM_ART_BYTES) {
                        throw IOException("Album art exceeds $MAX_ALBUM_ART_BYTES bytes")
                    }
                    output.write(buffer, 0, bytesRead)
                }
                inputStream.close()
            }
            output.flush()
            output.close()
            cacheItem.commit()

            // Now it's in the disk cache, the getAlbumArt() function should be able to read it
            // So notify the mpris plugins of the fetched art
            for (mpris in registeredPlugins) {
                val stringUrl = url.toString()
                mpris.fetchedAlbumArt(stringUrl)
            }
        } catch (e: Exception) {
            android.util.Log.w("AlbumArtCache", "Album art failed (${e.javaClass.simpleName})")
            try {
                cacheItem.abort()
            } catch (e: IOException) {
                Log.e("DeskLink/Mpris/AlbumArtCache", "Problem with the disk cache", e)
            }
            //Mark the fetch as failed in the memory cache
            memoryCache.put(url.toString(), MemoryCacheItem(true))
        } finally {
            payload?.close()
        }

        fetchEnded(url)
        //Fetch the next url (if any)
        initiateFetch()
    }

    /**
     * Opens the http(s) connection
     *
     * @return True if succeeded
     */
    /**
     * Whether [host] resolves only to addresses outside this device's own
     * networks. Fails closed: an unresolvable host is treated as unsafe.
     */
    @WorkerThread
    private fun isPubliclyRoutable(host: String?): Boolean {
        if (host.isNullOrBlank()) return false
        return try {
            val addresses = java.net.InetAddress.getAllByName(host)
            addresses.isNotEmpty() && addresses.none { isPrivateAddress(it) || it.isAnyLocalAddress }
        } catch (_: java.net.UnknownHostException) {
            false
        }
    }

    @WorkerThread
    private fun openHttp(url: Uri): InputStream? {
        //Default android behaviour does not follow https -> http urls, so do this manually
        if (url.scheme !in arrayOf("http", "https")) {
            throw IllegalArgumentException("Invalid url: not http(s) in background album art fetch")
        }
        // TODO: Should use contentResolver from android instead of opening our own connection
        var currentUrl = URL(url.toString())
        var connection: HttpURLConnection
        loop@ for (i in 0..4) {
            // The peer chooses this URL, so without a check the phone can be
            // pointed at anything its own network can reach — a router admin
            // page, a metadata endpoint, a printer — and made to issue the
            // request from inside the LAN. Album art lives on the public
            // internet; anything local is refused, on every redirect hop too.
            if (!isPubliclyRoutable(currentUrl.host)) {
                Log.w(
                    "DeskLink/Mpris/AlbumArtCache",
                    "Refusing to fetch album art from a non-public address",
                )
                return null
            }
            connection = currentUrl.openConnection() as HttpURLConnection
            connection.connectTimeout = 10000
            connection.readTimeout = 10000
            connection.instanceFollowRedirects = false
            when (connection.responseCode) {
                HttpURLConnection.HTTP_MOVED_PERM, HttpURLConnection.HTTP_MOVED_TEMP -> {
                    var location = connection.getHeaderField("Location")
                    location = URLDecoder.decode(location, "UTF-8")
                    currentUrl = URL(currentUrl, location) // Deal with relative URLs
                    //Again, only support http(s)
                    if (currentUrl.protocol !in arrayOf("http", "https")) {
                        return null
                    }
                    connection.disconnect()
                    continue@loop
                }
            }

            //Found a non-redirecting connection, so do something with it
            return connection.inputStream
        }
        return null
    }
}
