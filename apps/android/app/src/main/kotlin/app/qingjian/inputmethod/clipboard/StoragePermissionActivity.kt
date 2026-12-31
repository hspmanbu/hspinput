package app.qingjian.inputmethod.clipboard

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.Settings

/**
 * 申请保存局域网同步文件至 `/Download/hspinput` 所需的存储权限：
 * - Android 11+ (API 30+)：引导授予 `MANAGE_EXTERNAL_STORAGE`（所有文件访问权限）。
 * - Android 10 及以下 (API 26–29)：运行时申请 `WRITE_EXTERNAL_STORAGE`。
 */
class StoragePermissionActivity : Activity() {
    private var launchedManageSettings = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (hasPermission(this)) {
            complete(true)
            return
        }
        if (savedInstanceState == null) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                launchedManageSettings = true
                val intent = Intent(
                    Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                    Uri.parse("package:$packageName"),
                )
                runCatching { startActivity(intent) }.onFailure {
                    runCatching { startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)) }
                        .onFailure { complete(false) }
                }
            } else {
                requestPermissions(arrayOf(Manifest.permission.WRITE_EXTERNAL_STORAGE), REQUEST)
            }
        }
    }

    override fun onResume() {
        super.onResume()
        if (launchedManageSettings) {
            launchedManageSettings = false
            complete(hasPermission(this))
        }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        if (requestCode != REQUEST) return
        complete(grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED)
    }

    private fun complete(granted: Boolean) {
        finish()
        pending?.invoke(granted)
        pending = null
    }

    override fun onDestroy() {
        if (isFinishing && pending != null && !isChangingConfigurations) {
            pending?.invoke(false)
            pending = null
        }
        super.onDestroy()
    }

    companion object {
        private const val REQUEST = 2
        private var pending: ((Boolean) -> Unit)? = null

        fun hasPermission(context: Context): Boolean =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Environment.isExternalStorageManager()
            } else {
                context.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
            }

        fun request(context: Context, onResult: (Boolean) -> Unit) {
            if (hasPermission(context)) {
                onResult(true)
                return
            }
            pending = onResult
            context.startActivity(
                Intent(context, StoragePermissionActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION),
            )
        }
    }
}
