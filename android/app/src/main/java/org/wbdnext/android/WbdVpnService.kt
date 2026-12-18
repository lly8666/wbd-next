package org.wbdnext.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.net.VpnService
import android.os.ParcelFileDescriptor
import android.content.Intent
import java.io.IOException

/**
 * Android OS boundary only. No independent TLS/AEAD implementation.
 *
 * Native must first authenticate the original Go session and attest ready.
 * JNI is not yet linked in this branch: fail CLOSED without creating a VPN.
 * The bridge MUST call protect(fd) before any underlay connect to avoid VPN
 * recursion, and duplicates the borrowed TUN fd before reporting attach success.
 */
class WbdVpnService : VpnService() {
    companion object {
        const val ACTION_CONNECT = "org.wbdnext.android.CONNECT"
        const val ACTION_STOP = "org.wbdnext.android.STOP"
        private const val CHANNEL = "wbd-vpn"
        private const val NOTIFICATION_ID = 5401
    }
    private val session = VpnTunSession<ParcelFileDescriptor>()

    data class PreparedLease(val address: String, val prefixLength: Int, val mtu: Int)

    fun interface SocketProtector {
        fun protect(fd: Int): Boolean
    }

    private object NativeOwner {
        private val available = runCatching { System.loadLibrary("wbd_android_client") }.isSuccess
        fun loaded() = available
        external fun preparedAuthenticatedLease(): PreparedLease?
        // True means the core has adopted a duplicate; Java still owns the original.
        external fun attachBorrowedTun(tunFd: Int, protector: SocketProtector): Boolean
        // Must join kernel IO, release loans and close owned TUN before true.
        external fun stopOwnedTun(): Boolean
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            closeOwner()
            stopSelf()
            return START_NOT_STICKY
        }
        if (intent?.action != ACTION_CONNECT || VpnService.prepare(this) != null || !NativeOwner.loaded()) {
            stopSelf(startId)
            return START_NOT_STICKY
        }
        val lease = runCatching { NativeOwner.preparedAuthenticatedLease() }.getOrNull()
        if (lease == null) {
            stopSelf(startId)
            return START_NOT_STICKY
        }
        val channel = NotificationChannel(CHANNEL, "WBD VPN", NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        val notification = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle("WBD VPN").setContentText("Connecting authenticated tunnel")
            .build()
        startForeground(NOTIFICATION_ID, notification)

        try {
            val attached = session.start(VpnService.prepare(this) == null, {
                Builder().setSession("WBD Next")
                    .setMtu(lease.mtu)
                    .addAddress(lease.address, lease.prefixLength)
                    .addRoute("0.0.0.0", 0)
                    .establish()
            }, { tun ->
                NativeOwner.attachBorrowedTun(tun.fd, SocketProtector { fd -> protect(fd) })
            }, { stopNative() })
            if (!attached && !session.active()) stopSelf(startId)
        } catch (_: Exception) {
            closeOwner()
            stopSelf(startId)
        } catch (_: LinkageError) {
            closeOwner()
            stopSelf(startId)
        }
        return START_NOT_STICKY
    }

    override fun onRevoke() {
        closeOwner()
        super.onRevoke()
        stopSelf()
    }

    override fun onDestroy() {
        closeOwner()
        super.onDestroy()
    }

    private fun stopNative() {
        if (!NativeOwner.stopOwnedTun()) throw IOException("Native owner has not joined")
    }

    private fun closeOwner() {
        runCatching { session.stop { stopNative() } }
    }
}
