package com.tracedlaps.app

import android.content.Intent
import android.os.Bundle
import android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
import dev.rune.RuneActivity
import dev.traced.BackgroundPlugin
import dev.traced.GpsPlugin
import dev.traced.ImuPlugin
import dev.traced.RecordingService
import dev.traced.StoragePlugin

/** Rune's window, and what the plugins need an activity for: dialogs, their answers, and files opened with Traced. */
class MainActivity : RuneActivity() {
    override fun nativeLibraryName() = LIBRARY

    /** Everything Rust may call or take on start is ready before super starts it. */
    override fun onCreate(savedInstanceState: Bundle?) {
        val previous = current
        current = this
        if (previous == null) {
            System.loadLibrary(LIBRARY)
            register(GpsPlugin(), ImuPlugin(), BackgroundPlugin(), StoragePlugin())
        } else { // recreated, maybe while recording
            window.addFlags(previous.window.attributes.flags and FLAG_KEEP_SCREEN_ON)
        }
        if (savedInstanceState == null) StoragePlugin.receive(this, intent)
        super.onCreate(savedInstanceState)
    }

    /** Android refuses the service to an app that was just left: a recording gets it on return. */
    override fun onResume() {
        super.onResume()
        if (RecordingService.wanted) runCatching { RecordingService.start(this) }
    }

    /** Rust takes the file on resume. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        StoragePlugin.receive(this, intent)
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) = when (requestCode) {
        LOCATION -> GpsPlugin.onPermissionResult()
        NOTIFICATIONS -> BackgroundPlugin.onNotificationResult()
        else -> super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    }

    override fun onActivityResult(
        requestCode: Int,
        resultCode: Int,
        data: Intent?,
    ) = when (requestCode) {
        FILE -> StoragePlugin.onFileChosen(data?.data.takeIf { resultCode == RESULT_OK })
        else -> super.onActivityResult(requestCode, resultCode, data)
    }

    /** Hands Rust the plugins, for the life of the process. */
    private external fun register(
        gps: GpsPlugin,
        imu: ImuPlugin,
        background: BackgroundPlugin,
        storage: StoragePlugin,
    )

    companion object {
        private const val LIBRARY = "traced_app"

        // Request codes; Rune's are 0x5255 to 0x5267.
        const val LOCATION = 1
        const val NOTIFICATIONS = 2
        const val FILE = 3

        /** The latest activity, kept once destroyed: a recording outlives it. */
        @Volatile
        var current: MainActivity? = null
            private set
    }
}
