package org.wbdnext.rootclient;

import android.content.Context;

// This preference belongs to the device, not the exported server profile.
final class RootBackgroundSetting {
    private static final String PREF="wbd_owner_lifetime", KEY="keep_connected_after_task_removed";
    static final boolean DEFAULT_ENABLED=true;
    static boolean enabled(Context c) {
        return c.getSharedPreferences(PREF,Context.MODE_PRIVATE).getBoolean(KEY,DEFAULT_ENABLED);
    }
    static void set(Context c,boolean choice) {
        c.getSharedPreferences(PREF,Context.MODE_PRIVATE).edit().putBoolean(KEY,choice).apply();
    }
    static boolean retain(boolean allowed,boolean active,boolean stopping) {
        return allowed&&active&&!stopping;
    }
}
