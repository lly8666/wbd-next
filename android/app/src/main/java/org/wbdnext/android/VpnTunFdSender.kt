package org.wbdnext.android

import android.net.LocalSocket
import android.net.LocalSocketAddress
import android.os.ParcelFileDescriptor
import java.io.IOException

internal object VpnTunFdSender {
    val sessionPattern = Regex("wbd-vpnfd-[0-9a-f]{24}")
    private val offerPattern = Regex("WBDVPN1 ((?:[0-9]{1,3}[.]){3}[0-9]{1,3})/32 ([0-9]{3,4})")
    data class Offer(val address: String, val mtu: Int)

    fun readAuthenticatedOffer(socket: LocalSocket, session: String): Offer {
        if (!sessionPattern.matches(session)) throw IOException("Invalid private VPN session")
        socket.connect(LocalSocketAddress(session, LocalSocketAddress.Namespace.ABSTRACT))
        if (socket.peerCredentials.uid != 0) throw IOException("Unexpected native session owner")
        socket.soTimeout = 20000
        val bytes = ByteArray(128)
        val size = socket.inputStream.read(bytes)
        val fields = if (size in 1..127) offerPattern.matchEntire(String(bytes, 0, size, Charsets.US_ASCII)) else null
        if (fields == null) throw IOException("Invalid authenticated VPN offer")
        val address = fields.groupValues[1]
        val mtu = fields.groupValues[2].toInt()
        if (!address.split(".").all { it.toInt() in 0..255 } || mtu !in 576..1500) {
            throw IOException("Invalid authenticated VPN lease or MTU")
        }
        return Offer(address, mtu)
    }

    fun sendAndAwaitAdoption(socket: LocalSocket, descriptor: ParcelFileDescriptor): Boolean {
        socket.setFileDescriptorsForSend(arrayOf(descriptor.fileDescriptor))
        try {
            socket.outputStream.write('T'.code)
        } finally {
            socket.setFileDescriptorsForSend(null)
        }
        return socket.inputStream.read() == 'A'.code
    }
}
