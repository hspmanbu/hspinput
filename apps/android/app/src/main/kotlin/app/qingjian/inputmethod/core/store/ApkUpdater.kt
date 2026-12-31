package app.qingjian.inputmethod.core.store

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import app.qingjian.inputmethod.clipboard.ClipboardImageProvider
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

/** 安卓应用内 APK 下载与安装辅助。 */
object ApkUpdater {
    @Volatile
    var downloading = false
        private set

    fun updateDir(context: Context): File = File(context.cacheDir, "updates").apply { mkdirs() }

    fun downloadAndInstall(
        context: Context,
        url: String,
        onProgress: (Int) -> Unit,
        onDone: (Boolean, String) -> Unit,
    ) {
        if (downloading) return
        if (!url.startsWith("http://") && !url.startsWith("https://")) {
            onDone(false, "无效的下载地址")
            return
        }
        downloading = true
        val app = context.applicationContext
        val dir = updateDir(app)
        val tmp = File(dir, "hspinput-update.apk.tmp")
        val apk = File(dir, "hspinput-update.apk")
        thread(name = "hspinput-apk-update", isDaemon = true) {
            try {
                val conn = (URL(url).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 15_000
                    readTimeout = 30_000
                    instanceFollowRedirects = true
                }
                try {
                    if (conn.responseCode !in 200..299) error("HTTP ${conn.responseCode}")
                    val total = conn.contentLengthLong
                    var done = 0L
                    var last = -1
                    conn.inputStream.use { input ->
                        FileOutputStream(tmp).use { output ->
                            val buf = ByteArray(64 * 1024)
                            while (true) {
                                val n = input.read(buf)
                                if (n <= 0) break
                                output.write(buf, 0, n)
                                done += n
                                if (total > 0) {
                                    val pct = ((done * 100L) / total).toInt().coerceIn(0, 100)
                                    if (pct != last) {
                                        last = pct
                                        onProgress(pct)
                                    }
                                }
                            }
                        }
                    }
                    if (!tmp.renameTo(apk)) {
                        tmp.copyTo(apk, overwrite = true)
                        tmp.delete()
                    }
                } finally {
                    conn.disconnect()
                }
                downloading = false
                if (!app.packageManager.canRequestPackageInstalls()) {
                    val permIntent = Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:${app.packageName}"),
                    ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    app.startActivity(permIntent)
                    onDone(false, "请授予「安装未知应用」权限后重试安装")
                    return@thread
                }
                val uri = ClipboardImageProvider.updateUriOf(apk.name)
                val install = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(uri, "application/vnd.android.package-archive")
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                app.startActivity(install)
                onDone(true, "已拉起系统安装器")
            } catch (e: Exception) {
                tmp.delete()
                downloading = false
                onDone(false, "更新下载失败：${e.message}")
            }
        }
    }
}
