package dev.elysium.elysium_game

import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.File
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.app.Activity
import io.flutter.embedding.engine.plugins.FlutterPlugin
import io.flutter.embedding.engine.plugins.activity.ActivityAware
import io.flutter.embedding.engine.plugins.activity.ActivityPluginBinding
import io.flutter.plugin.common.PluginRegistry
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import kotlin.concurrent.thread

/** Sound for Damn games: `load` keeps a sound's samples under an id,
 *  `play` {id, volume, loop, side, voice} plays it (`volume` {voice, volume,
 *  seconds} moves that one's volume, `side` {voice, side, seconds} where
 *  it's heard, `stop` {voice} ends it). The Dart side makes the samples (tones and WAV
 *  files), so every platform plays the same ones. Also `share` {name,
 *  bytes}: the share sheet with that file, and `copyPicture` {bytes}: a PNG
 *  on the clipboard (both through [ElysiumFiles]), and `pickFiles` {accept,
 *  multiple, camera}: the system's document picker or the camera, answered
 *  with each file's {name, type, bytes} (none when cancelled). */
class ElysiumGamePlugin : FlutterPlugin, MethodChannel.MethodCallHandler, ActivityAware, PluginRegistry.ActivityResultListener {
    private var channel: MethodChannel? = null
    private var context: Context? = null
    private var activity: ActivityPluginBinding? = null
    /** The pick waiting for its answer, and the camera's photo's address. */
    private var picking: MethodChannel.Result? = null
    private var photo: Uri? = null
    private val pickCode = 0x4e1f

    override fun onAttachedToActivity(binding: ActivityPluginBinding) {
        activity = binding
        binding.addActivityResultListener(this)
    }

    override fun onDetachedFromActivityForConfigChanges() = onDetachedFromActivity()

    override fun onReattachedToActivityForConfigChanges(binding: ActivityPluginBinding) = onAttachedToActivity(binding)

    override fun onDetachedFromActivity() {
        activity?.removeActivityResultListener(this)
        activity = null
    }

    /** What the picker or the camera gave: the files, read whole. */
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?): Boolean {
        if (requestCode != pickCode) return false
        val result = picking ?: return true
        picking = null
        val ctx = context
        if (resultCode != Activity.RESULT_OK || ctx == null) {
            result.success(emptyList<Any>())
            return true
        }
        val uris = ArrayList<Uri>()
        val taken = photo
        photo = null
        if (taken != null) {
            uris.add(taken)
        } else {
            val clips = data?.clipData
            if (clips != null) for (i in 0 until clips.itemCount) uris.add(clips.getItemAt(i).uri)
            else data?.data?.let { uris.add(it) }
        }
        thread {
            val files = uris.mapNotNull { uri ->
                try {
                    val bytes = ctx.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: return@mapNotNull null
                    var name = uri.lastPathSegment ?: "file"
                    ctx.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                        if (c.moveToFirst()) c.getString(0)?.let { name = it }
                    }
                    val type = ctx.contentResolver.getType(uri) ?: ElysiumFiles.typeOf(name)
                    mapOf("name" to name, "type" to type, "bytes" to bytes)
                } catch (e: Exception) {
                    null
                }
            }
            android.os.Handler(android.os.Looper.getMainLooper()).post { result.success(files) }
        }
        return true
    }
    private val clips = HashMap<String, Pair<FloatArray, Int>>()

    override fun onAttachedToEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        context = binding.applicationContext
        channel = MethodChannel(binding.binaryMessenger, "elysium/game").also { it.setMethodCallHandler(this) }
    }

    override fun onDetachedFromEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        channel?.setMethodCallHandler(null)
        channel = null
        voices.values.forEach { it.stopped = true }
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "load" -> {
                val id = call.argument<String>("id") ?: return result.error("args", "no id", null)
                val samples = call.argument<FloatArray>("samples") ?: FloatArray(0)
                val rate = call.argument<Number>("rate")?.toInt() ?: 48000
                clips[id] = Pair(samples, rate)
                result.success(null)
            }
            "play" -> {
                val clip = clips[call.argument<String>("id")]
                val volume = call.argument<Number>("volume")?.toFloat() ?: 1f
                val loop = call.argument<Boolean>("loop") ?: false
                val number = call.argument<Number>("voice")?.toInt() ?: 0
                if (clip != null && clip.first.isNotEmpty()) {
                    val voice = Voice(Moving(volume), Moving(call.argument<Number>("side")?.toFloat() ?: 0f))
                    voices[number] = voice
                    thread { playOrSkip(clip.first, clip.second, loop, number, voice) }
                }
                result.success(null)
            }
            "volume" -> {
                voices[call.argument<Number>("voice")?.toInt() ?: 0]?.volume?.go(call.argument<Number>("volume")?.toFloat() ?: 1f, call.argument<Number>("seconds")?.toDouble() ?: 0.0)
                result.success(null)
            }
            "side" -> {
                voices[call.argument<Number>("voice")?.toInt() ?: 0]?.side?.go(call.argument<Number>("side")?.toFloat() ?: 0f, call.argument<Number>("seconds")?.toDouble() ?: 0.0)
                result.success(null)
            }
            "stop" -> {
                voices[call.argument<Number>("voice")?.toInt() ?: 0]?.stopped = true
                result.success(null)
            }
            "share" -> {
                val ctx = context
                val name = call.argument<String>("name") ?: "file"
                val bytes = call.argument<ByteArray>("bytes")
                if (ctx != null && bytes != null) {
                    val uri = ElysiumFiles.keep(ctx, name, bytes)
                    val send = Intent(Intent.ACTION_SEND).apply {
                        type = ElysiumFiles.typeOf(name)
                        putExtra(Intent.EXTRA_STREAM, uri)
                        clipData = ClipData.newRawUri(name, uri)
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                    ctx.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION))
                }
                result.success(null)
            }
            "shareText" -> {
                val ctx = context
                val text = call.argument<String>("text")
                if (ctx != null && text != null) {
                    val send = Intent(Intent.ACTION_SEND).apply {
                        type = "text/plain"
                        putExtra(Intent.EXTRA_TEXT, text)
                        call.argument<String>("title")?.let { putExtra(Intent.EXTRA_SUBJECT, it) }
                    }
                    ctx.startActivity(Intent.createChooser(send, call.argument<String>("title")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                }
                result.success(null)
            }
            "pickFiles" -> {
                val act = activity?.activity ?: return result.success(emptyList<Any>())
                picking?.success(emptyList<Any>())
                picking = result
                val camera = call.argument<String>("camera") ?: ""
                if (camera.isNotEmpty()) {
                    // The camera writes the photo where the app's own files are.
                    val uri = ElysiumFiles.place(act, "photo-" + System.currentTimeMillis() + ".jpg")
                    photo = uri
                    val shoot = Intent(android.provider.MediaStore.ACTION_IMAGE_CAPTURE).apply {
                        putExtra(android.provider.MediaStore.EXTRA_OUTPUT, uri)
                        clipData = ClipData.newRawUri("photo", uri)
                        addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        if (camera == "front") putExtra("android.intent.extras.CAMERA_FACING", 1)
                    }
                    act.startActivityForResult(shoot, pickCode)
                } else {
                    val accept = call.argument<List<String>>("accept") ?: emptyList()
                    val types = accept.mapNotNull { a ->
                        val t = a.trim().lowercase()
                        if (t.startsWith(".")) MimeTypeMap.getSingleton().getMimeTypeFromExtension(t.substring(1)) else t
                    }
                    val open = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                        addCategory(Intent.CATEGORY_OPENABLE)
                        type = if (types.size == 1) types[0] else "*/*"
                        if (types.size > 1) putExtra(Intent.EXTRA_MIME_TYPES, types.toTypedArray())
                        putExtra(Intent.EXTRA_ALLOW_MULTIPLE, call.argument<Boolean>("multiple") == true)
                    }
                    act.startActivityForResult(open, pickCode)
                }
            }
            "copyPicture" -> {
                val ctx = context
                val bytes = call.argument<ByteArray>("bytes")
                if (ctx == null || bytes == null) return result.success(false)
                val uri = ElysiumFiles.keep(ctx, "picture.png", bytes)
                val board = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                board.setPrimaryClip(ClipData.newUri(ctx.contentResolver, "picture", uri))
                result.success(true)
            }
            else -> result.notImplemented()
        }
    }

    /** Something playing: what its handle asks for, read by its thread. */
    private class Voice(val volume: Moving, val side: Moving) {
        @Volatile var stopped = false

        /** Each ear's loudness at this moment: the near one's is the volume,
         *  the far one's falls to nothing at the very side. */
        @Suppress("DEPRECATION")
        fun tell(track: AudioTrack) {
            val (loud, at) = Pair(volume.now(), side.now())
            val far = loud * maxOf(0f, kotlin.math.cos(kotlin.math.abs(at) * Math.PI.toFloat() / 2))
            track.setStereoVolume(if (at > 0) far else loud, if (at < 0) far else loud)
        }
    }

    /** A number on its way to another. */
    private class Moving(start: Float) {
        private var from = start
        private var to = start
        private var since = 0L
        private var over = 0L

        @Synchronized fun go(target: Float, seconds: Double) {
            from = now()
            to = target
            since = System.nanoTime()
            over = (seconds * 1e9).toLong()
        }

        /** What it is at this moment. */
        @Synchronized fun now(): Float {
            val gone = System.nanoTime() - since
            return if (gone >= over) to else from + (to - from) * (gone.toDouble() / over).toFloat()
        }
    }

    private val voices = java.util.concurrent.ConcurrentHashMap<Int, Voice>()

    /** A device with no usable sound output (or none free) throws here, on a
     *  thread of its own, which would end the app: the game goes on without
     *  the sound. */
    private fun playOrSkip(samples: FloatArray, rate: Int, loop: Boolean, number: Int, voice: Voice) {
        try {
            play(samples, rate, loop, voice)
        } catch (e: RuntimeException) {
            android.util.Log.w("Damn", "a sound couldn't play: ${e.message}")
        } finally {
            voices.remove(number)
        }
    }

    private fun play(samples: FloatArray, rate: Int, loop: Boolean, voice: Voice) {
        // A short sound is handed over whole (it starts sooner); a long one,
        // or one that loops, in pieces as it plays.
        val whole = !loop && samples.size <= rate * 5
        val least = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_FLOAT)
        val track = AudioTrack.Builder()
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_GAME)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build()
            )
            .setAudioFormat(
                AudioFormat.Builder()
                    .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
                    .setSampleRate(rate)
                    .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                    .build()
            )
            .setTransferMode(if (whole) AudioTrack.MODE_STATIC else AudioTrack.MODE_STREAM)
            .setBufferSizeInBytes(if (whole) samples.size * 4 else maxOf(least, rate / 10 * 4))
            .build()
        try {
            voice.tell(track)
            if (whole) {
                track.write(samples, 0, samples.size, AudioTrack.WRITE_BLOCKING)
                track.play()
                wait(track, voice, samples.size * 1000L / rate + 50)
            } else {
                track.play()
                val piece = maxOf(1, rate / 50)
                var at = 0
                while (!voice.stopped && at < samples.size) {
                    voice.tell(track)
                    val wrote = track.write(samples, at, minOf(piece, samples.size - at), AudioTrack.WRITE_BLOCKING)
                    if (wrote <= 0) break
                    at += wrote
                    if (loop && at >= samples.size) at = 0
                }
                if (!voice.stopped) {
                    // What's left in the track plays out.
                    track.stop()
                    wait(track, voice, 150)
                }
            }
            track.setVolume(0f)
        } finally {
            track.release()
        }
    }

    /** Let the track play for this long, following its handle. */
    private fun wait(track: AudioTrack, voice: Voice, ms: Long) {
        val end = System.nanoTime() + ms * 1_000_000
        while (!voice.stopped && System.nanoTime() < end) {
            Thread.sleep(10)
            voice.tell(track)
        }
    }
}

/** The files the app hands to other apps (a shared file, a copied picture),
 *  kept in its cache folder and read through content:// addresses. Its own
 *  small provider, so the plugin needs no AndroidX library. */
class ElysiumFiles : ContentProvider() {
    companion object {
        private fun folder(ctx: Context) = File(ctx.cacheDir, "elysium-shared").also { it.mkdirs() }

        fun authority(ctx: Context) = ctx.packageName + ".elysium.files"

        /** Keep the bytes under name (a plain name) and give its address. */
        fun keep(ctx: Context, name: String, bytes: ByteArray): Uri {
            val plain = File(name).name.ifEmpty { "file" }
            File(folder(ctx), plain).writeBytes(bytes)
            return Uri.Builder().scheme("content").authority(authority(ctx)).appendPath(plain).build()
        }

        /** An address the camera writes a photo to (read back after). */
        fun place(ctx: Context, name: String): Uri {
            val plain = File(name).name.ifEmpty { "photo.jpg" }
            File(folder(ctx), plain).createNewFile()
            return Uri.Builder().scheme("content").authority(authority(ctx)).appendPath(plain).build()
        }

        fun typeOf(name: String): String =
            MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream"
    }

    private fun fileOf(uri: Uri): File? {
        val ctx = context ?: return null
        val name = uri.lastPathSegment ?: return null
        val f = File(folder(ctx), File(name).name)
        return if (f.isFile) f else null
    }

    override fun onCreate() = true

    override fun getType(uri: Uri): String = typeOf(uri.lastPathSegment ?: "")

    // Read, or written once by the camera (a photo's place it made).
    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor? =
        fileOf(uri)?.let { ParcelFileDescriptor.open(it, if (mode.contains('w')) ParcelFileDescriptor.MODE_WRITE_ONLY or ParcelFileDescriptor.MODE_TRUNCATE else ParcelFileDescriptor.MODE_READ_ONLY) }

    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor? {
        val f = fileOf(uri) ?: return null
        val cols = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        return MatrixCursor(cols, 1).apply {
            addRow(cols.map { if (it == OpenableColumns.SIZE) f.length() else if (it == OpenableColumns.DISPLAY_NAME) f.name else null })
        }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?) = 0

    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?) = 0
}
