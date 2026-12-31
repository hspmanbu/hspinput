package app.qingjian.inputmethod.clipboard

import android.content.Context
import android.content.Intent
import android.media.MediaScannerConnection
import android.os.Environment
import android.webkit.MimeTypeMap
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.core.store.ClipboardStore
import java.io.File

/**
 * 局域网同步文件的本地保存目录与打开/分享辅助：
 * 默认保存至 `/storage/emulated/0/Download/hspinput/`，同名冲突时自动追加 ` (1)`、` (2)` 编号。
 */
object ClipboardFileSaver {
    const val SUB_DIR = "hspinput"

    @Suppress("DEPRECATION")
    fun targetDir(): File {
        val downloads = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        return File(downloads, SUB_DIR)
    }

    /** 避免覆盖已有文件：若 `name` 已存在，则依次尝试 `stem (1).ext`。 */
    fun uniqueTargetFile(name: String): File {
        val dir = targetDir()
        if (!dir.exists()) dir.mkdirs()
        val safeName = name.replace(Regex("[/\\\\:*?\"<>|]"), "_").ifBlank { "file" }
        val candidate = File(dir, safeName)
        if (!candidate.exists()) return candidate
        val dot = safeName.lastIndexOf('.')
        val (stem, ext) = if (dot > 0) safeName.substring(0, dot) to safeName.substring(dot) else safeName to ""
        var index = 1
        while (true) {
            val next = File(dir, "$stem ($index)$ext")
            if (!next.exists()) return next
            index++
        }
    }

    /** 流式从已配对设备拉取单个文件并落盘至 `/Download/hspinput/`。在后台线程调用。 */
    fun pullAndSave(
        context: Context,
        peerId: String,
        recordId: String,
        fileIndex: Int,
        name: String,
        size: Long,
        sha256: String,
    ): Result<File> {
        if (!StoragePermissionActivity.hasPermission(context)) {
            return Result.failure(IllegalStateException("缺少文件访问权限"))
        }
        val dest = uniqueTargetFile(name)
        val err = runCatching {
            Native.clipboardSyncPullFile(
                ClipboardStore.userDir(context),
                peerId,
                recordId,
                fileIndex,
                size,
                sha256,
                dest.absolutePath,
            )
        }.getOrElse { return Result.failure(it) }
        if (!err.isNullOrEmpty()) return Result.failure(IllegalStateException(err))
        MediaScannerConnection.scanFile(context.applicationContext, arrayOf(dest.absolutePath), null, null)
        return Result.success(dest)
    }

    fun formatSize(bytes: Long): String {
        if (bytes < 1024L) return "$bytes B"
        val units = arrayOf("KB", "MB", "GB", "TB")
        var value = bytes / 1024.0
        var unit = 0
        while (value >= 1024.0 && unit + 1 < units.size) {
            value /= 1024.0
            unit++
        }
        return if (value < 100.0) String.format("%.1f %s", value, units[unit]) else String.format("%.0f %s", value, units[unit])
    }

    fun share(context: Context, file: File) {
        runCatching {
            val uri = ClipboardImageProvider.downloadUriOf(file.name)
            val ext = file.extension.lowercase()
            val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "*/*"
            val intent = Intent(Intent.ACTION_SEND).apply {
                type = mime
                putExtra(Intent.EXTRA_STREAM, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            context.startActivity(Intent.createChooser(intent, file.name).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }
}
