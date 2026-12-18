package org.wbdnext.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.net.LocalSocket
import android.net.VpnService
import android.os.ParcelFileDescriptor
import android.content.Intent
import java.util.concurrent.atomic.AtomicReference

/** Development entry: requires an already authorized, separate Root carrier. */
class WbdVpnService : VpnService() {
    companion object {
        const val ACTION_CONNECT = "org.wbdnext.android.CONNECT"
        const val ACTION_STOP = "org.wbdnext.android.STOP"
        const val EXTRA_SESSION = "privateSession"
        private const val CHANNEL = "wbd-vpn"
        private const val NOTIFICATION_ID = 5401
    }

    private val session = VpnTunSession<ParcelFileDescriptor>()
    private val current = AtomicReference<LocalSocket?>()

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            closeOwner()
            stopSelf()
            return START_NOT_STICKY
        }
        val endpoint = intent?.getStringExtra(EXTRA_SESSION)
        if (intent?.action != ACTION_CONNECT || endpoint == null ||
            !VpnTunFdSender.sessionPattern.matches(endpoint) || VpnService.prepare(this) != null) {
            stopSelf(startId)
            return START_NOT_STICKY
        }
        val socket = LocalSocket(LocalSocket.SOCKET_SEQPACKET)
        if (!current.compareAndSet(null, socket)) {
            socket.close()
            return START_NOT_STICKY
        }
        val channel = NotificationChannel(CHANNEL, "WBD VPN", NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        val notification = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle("WBD VPN")
            .setContentText("Starting the authenticated tunnel")
            .build()
        startForeground(NOTIFICATION_ID, notification)
        Thread({
            try {
                val offer = VpnTunFdSender.readAuthenticatedOffer(socket, endpoint)
                if (current.get() !== socket || VpnService.prepare(this) != null) return@Thread
                val attached = session.start(true, {
                    Builder().setSession("WBD Next")
                        .setMtu(offer.mtu)
                        .addAddress(offer.address, 32)
                        .addRoute("0.0.0.0", 0)
                        .establish()
                }, { tun ->
                    VpnTunFdSender.sendAndAwaitAdoption(socket, tun)
                }, { socket.close() })
                if (attached) {
                    socket.soTimeout = 0
                    // Keep this private control channel open for exactly this VPN lifetime.
                    socket.inputStream.read()
                }
            } catch (_: Exception) {
                // A rejected or interrupted handoff is not a live session.
            } finally {
                if (current.compareAndSet(socket, null)) {
                    runCatching { session.stop { socket.close() } }
                    runCatching { socket.close() }
                    stopSelf()
                }
            }
        }, "wbd-vpn-lifetime").start()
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

    private fun closeOwner() {
        val socket = current.getAndSet(null) ?: return
        // Break connect/offer/ack waits first, then close the OS lease.
        runCatching { socket.close() }
        runCatching { session.stop {} }
    }
}
