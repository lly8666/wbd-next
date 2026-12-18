package org.wbdnext.android

import android.net.LocalSocket
import android.net.LocalSocketAddress
import android.os.ParcelFileDescriptor
import java.io.IOException

/**
 * Sender side of a private, session-scoped FD channel. The caller must already
 * own the authorized VPN descriptor and choose the established trusted peer.
 * This transfers a reference only; it never means the core has activated.
 */
internal object VpnTunFdSender {
    fun send(connectedPeer: LocalSocket, expectedPeerUid: Int, descriptor: ParcelFileDescriptor) {
        connectedPeer.use { socket ->
            if (socket.peerCredentials.uid != expectedPeerUid) {
                throw IOException("Unexpected native session owner")
            }
            socket.setFileDescriptorsForSend(arrayOf(descriptor.fileDescriptor))
            try {
                socket.outputStream.write('T'.code)
            } finally {
                socket.setFileDescriptorsForSend(null)
            }
        }
    }

    fun connectAndSend(privateSessionPath: String, expectedPeerUid: Int, descriptor: ParcelFileDescriptor) {
        LocalSocket(LocalSocket.SOCKET_SEQPACKET).use { socket ->
            socket.connect(LocalSocketAddress(privateSessionPath, LocalSocketAddress.Namespace.FILESYSTEM))
            send(socket, expectedPeerUid, descriptor)
        }
    }
}
