package org.wbdnext.android

import android.app.Activity
import android.content.Intent
import android.net.VpnService
import android.os.Bundle

/** Entry for an explicit full-device connect gesture in the development app. */
class VpnConsentActivity : Activity() {
    companion object { private const val REQUEST_VPN = 3073 }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState != null) return
        val consent = VpnService.prepare(this)
        if (consent != null) startActivityForResult(consent, REQUEST_VPN)
        else connectIfAuthorized()
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQUEST_VPN) {
            if (resultCode == RESULT_OK) connectIfAuthorized()
            else finish()
        }
    }

    private fun connectIfAuthorized() {
        if (VpnService.prepare(this) == null) {
            val session = intent.getStringExtra(WbdVpnService.EXTRA_SESSION)
            if (session != null && VpnTunFdSender.sessionPattern.matches(session)) {
                startForegroundService(Intent(this, WbdVpnService::class.java)
                    .setAction(WbdVpnService.ACTION_CONNECT).putExtra(WbdVpnService.EXTRA_SESSION, session))
            }
        }
        finish()
    }
}
